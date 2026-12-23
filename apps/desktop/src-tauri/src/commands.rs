//! Commands the window calls, and the take running in the background.
//!
//! A take runs on its own thread: the count-in and capture events go to the
//! window as `take:event`, then the take is evaluated and saved, and the
//! window gets `take:saved` (or `take:error`). The window shows the report
//! straight away, and the player can correct the grade or the findings
//! (`review_take`), or write a take's report to a file (`report_take`).
//!
//! Auto schedule keeps one session at a time ([`AppState::session`], also
//! saved in the profile so quitting does not lose it): the
//! window starts it, asks what to play, and tells it each take saved and
//! each escape hatch used (`session_act`). The clock is read once per
//! command ([`at_now`]), and everything below gets that time.
//!
//! Commands that read or write the log, or parse a score, run on a thread
//! of their own (see [`blocking`]), not on the main thread, which draws the
//! window. The log has two connections: commands that only read use one,
//! and a take is saved on the other, evaluated before it takes the log, so
//! the window is not held up while a take is saved.

use eval::Rating;
use practice::app::{
    self, Arrangement, Library, Ports, Profiles, Review, Saved, TakeRequest, TakeResult,
    TakeSummary,
};
use practice::capture::CaptureSettings;
use practice::catalogue::{self, Entry, Query};
use practice::items::{self, ItemChange, PieceStatusChange};
use practice::pipeline::{self, load_segment};
use practice::profiles::{self, Profile};
use practice::repertoire;
use practice::take_report::{self, ReportSaved};
use practice::view::{piece_view, segment_view, PieceView, SegmentView};
use schedule::{Action, AutoSession, Home, SessionView};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::Instant;
use store::Store;
use tauri::{AppHandle, Emitter, Manager, State};

/// Sends the virtual piano's MIDI messages, with when each was played.
type KeySender = mpsc::Sender<(Instant, Vec<u8>)>;

/// The open event log: one profile's, or the one `$PIANO_DB` names.
///
/// It holds two connections to the log. Commands that only read use
/// [`Log::read`]; adding a piece, saving a take and reviewing one use
/// [`Log::write`]. The log is in WAL mode, so reading goes on while a
/// take is written.
pub struct Log {
    writer: Mutex<Store>,
    reader: Mutex<Store>,
    path: PathBuf,
    /// Where the profiles are, and the one open; `None` with `$PIANO_DB`.
    profile: Option<(PathBuf, Profile)>,
}

impl Log {
    fn open(path: PathBuf, profile: Option<(PathBuf, Profile)>) -> anyhow::Result<Log> {
        let writer = open_store(&path)?;
        // After the writer, which makes and migrates the tables.
        let reader = Store::open_reader(&path)?;
        Ok(Log {
            writer: Mutex::new(writer),
            reader: Mutex::new(reader),
            path,
            profile,
        })
    }

    /// The log `$PIANO_DB` names: no other profiles.
    pub fn fixed(path: PathBuf) -> anyhow::Result<Log> {
        Log::open(path, None)
    }

    /// A profile's log, remembered as the one to open next time.
    pub fn profile(dir: PathBuf, p: Profile) -> anyhow::Result<Log> {
        let log = Log::open(p.path.clone(), None)?;
        // Not being able to remember it only means opening the first
        // profile next time.
        let _ = std::fs::write(dir.join(LAST_PROFILE), &p.id);
        Ok(Log {
            profile: Some((dir, p)),
            ..log
        })
    }

    /// The connection for reading.
    fn read(&self) -> Res<MutexGuard<'_, Store>> {
        self.reader.lock().map_err(err)
    }

    /// The connection for writing.
    fn write(&self) -> Res<MutexGuard<'_, Store>> {
        self.writer.lock().map_err(err)
    }

    /// Where the reports of this log's takes go: `reports` in the
    /// profiles' directory, or beside the log `$PIANO_DB` names.
    fn reports_dir(&self) -> PathBuf {
        match &self.profile {
            Some((dir, _)) => dir.join(REPORTS),
            None => self
                .path
                .parent()
                .map_or_else(|| PathBuf::from(REPORTS), |d| d.join(REPORTS)),
        }
    }

    /// What a report's file name says the take belongs to: the profile's
    /// id, or the stem of the log `$PIANO_DB` names.
    fn report_tag(&self) -> String {
        match &self.profile {
            Some((_, p)) => p.id.clone(),
            None => self
                .path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
        }
    }

    /// The open profile's name, read from its log each time: the CLI may
    /// have renamed it.
    fn name(&self, st: &Store) -> anyhow::Result<String> {
        Ok(match st.profile_name()? {
            Some(name) => name,
            None => match &self.profile {
                Some((_, p)) => profiles::unnamed(&p.id),
                None => self
                    .path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            },
        })
    }
}

fn open_store(path: &Path) -> anyhow::Result<Store> {
    // Logs made before hand and tempo variants existed get them now, and
    // repertoire segments take the library's names and tempos.
    practice::open_log(path)
}

/// The folder of take reports.
const REPORTS: &str = "reports";

/// The file in the profiles' directory naming the profile used last.
const LAST_PROFILE: &str = "last-profile";

/// The id of the profile used last, or the first one's.
pub fn last_profile(dir: &Path) -> String {
    std::fs::read_to_string(dir.join(LAST_PROFILE))
        .map(|s| s.trim().to_string())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| profiles::DEFAULT_ID.to_string())
}

pub struct AppState {
    /// The open log. Changing profile puts another in its place; a take
    /// keeps the log it started in.
    log: RwLock<Arc<Log>>,
    /// The repertoire, with what each score says about its piece and the
    /// score's revision.
    pub pieces: Vec<Entry>,
    /// Stop flag of the take being recorded, if any.
    pub running: Mutex<Option<Arc<AtomicBool>>>,
    /// Where the window's virtual piano sends its notes, while a take from
    /// the computer keyboard is recorded.
    pub keys: Mutex<Option<KeySender>>,
    /// The library as last sent to the window: what a search arranges,
    /// with no need to read the log for each letter typed. Made with this
    /// lock held, so the one kept is always the newest, and cleared by
    /// every command that changes the log ([`AppState::changed`]).
    library: Mutex<Option<Arc<Library>>>,
    /// The version the next library sent gets.
    versions: AtomicU64,
    /// The Auto-schedule session under way, in the open profile.
    session: Mutex<Option<AutoSession>>,
}

impl AppState {
    pub fn new(log: Log) -> anyhow::Result<AppState> {
        Ok(AppState {
            log: RwLock::new(Arc::new(log)),
            pieces: catalogue::catalogue()?,
            running: Mutex::new(None),
            keys: Mutex::new(None),
            library: Mutex::new(None),
            versions: AtomicU64::new(1),
            session: Mutex::new(None),
        })
    }

    /// The open log.
    fn log(&self) -> Res<Arc<Log>> {
        Ok(self.log.read().map_err(err)?.clone())
    }

    /// The log was written: the library kept for searches is out of date.
    /// Called once the write is done, with no connection held.
    fn changed(&self) {
        *lock(&self.library) = None;
    }
}

/// Lock, carrying on past a panic elsewhere that poisoned the lock.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Held by a take from the moment it claims [`AppState::running`]: when it
/// is dropped, however the take ends (an error while it is prepared, the
/// recording thread not starting, or a panic in it), the take gives back
/// `running` and the virtual piano, so another take can start and the
/// profile can change. After a panic it tells the window.
struct TakeGuard {
    app: AppHandle,
}

impl Drop for TakeGuard {
    fn drop(&mut self) {
        let state = self.app.state::<AppState>();
        // The keys first: once `running` is cleared, another take may
        // start and set its own.
        *lock(&state.keys) = None;
        *lock(&state.running) = None;
        if std::thread::panicking() {
            let _ = self.app.emit(
                "take:error",
                "The take stopped unexpectedly and was not saved.",
            );
        }
    }
}

type Res<T> = Result<T, String>;

/// Run a command's work on a thread that may block, off the main thread,
/// which draws the window.
async fn blocking<T, F>(app: AppHandle, f: F) -> Res<T>
where
    T: Send + 'static,
    F: FnOnce(&AppState) -> Res<T> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || f(&app.state::<AppState>()))
        .await
        .map_err(err)?
}

fn err(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

fn anyhow_err(e: anyhow::Error) -> String {
    format!("{e:#}")
}

#[tauri::command]
pub async fn library(app: AppHandle) -> Res<Library> {
    blocking(app, library_of).await
}

fn library_of(state: &AppState) -> Res<Library> {
    // Made with the kept library locked, so libraries are made one at a
    // time, each newer than the last, and a change to the log clears the
    // kept one only after any made before it. Locks are taken in one order
    // everywhere: `running`, `library`, the log, `session`, the store's
    // connection; `changed` is called with none of the last three held.
    let mut kept = lock(&state.library);
    let log = state.log()?;
    let st = log.read()?;
    let name = log.name(&st).map_err(anyhow_err)?;
    let mut lib = app::library(&st, &state.pieces, log.path.display().to_string(), name)
        .map_err(anyhow_err)?;
    lib.version = state.versions.fetch_add(1, Ordering::Relaxed);
    *kept = Some(Arc::new(lib.clone()));
    Ok(lib)
}

/// The pieces of the library last sent that a search finds, in order. A
/// tag the library no longer has (one saved in the window) finds nothing.
#[tauri::command]
pub async fn arrange_library(app: AppHandle, query: Query) -> Res<Arrangement> {
    blocking(app, move |state| {
        let kept = lock(&state.library).clone();
        let lib = match kept {
            Some(lib) => lib,
            None => Arc::new(library_of(state)?),
        };
        Ok(Arrangement::of(&lib, &query))
    })
    .await
}

#[tauri::command]
pub async fn add_piece(app: AppHandle, id: String) -> Res<()> {
    blocking(app, move |state| {
        let p = repertoire::pick(&[id], false).map_err(anyhow_err)?;
        let log = state.log()?;
        let added = repertoire::add_piece(&*log.write()?, &p[0]);
        state.changed();
        added.map_err(anyhow_err)?;
        Ok(())
    })
    .await
}

/// Put a segment away, with its variants; its takes are kept.
#[tauri::command]
pub async fn archive_segment(app: AppHandle, id: i64) -> Res<ItemChange> {
    blocking(app, move |state| {
        let log = state.log()?;
        let changed = items::archive_segment(&*log.write()?, id);
        state.changed();
        changed.map_err(anyhow_err)
    })
    .await
}

/// Bring an archived segment back, with its variants.
#[tauri::command]
pub async fn restore_segment(app: AppHandle, id: i64) -> Res<ItemChange> {
    blocking(app, move |state| {
        let log = state.log()?;
        let changed = items::restore_segment(&*log.write()?, id);
        state.changed();
        changed.map_err(anyhow_err)
    })
    .await
}

/// Give a segment another target tempo; its variants follow.
#[tauri::command]
pub async fn set_target_tempo(app: AppHandle, id: i64, bpm: f64) -> Res<ItemChange> {
    blocking(app, move |state| {
        let log = state.log()?;
        let changed = items::set_target_tempo(&*log.write()?, id, bpm);
        state.changed();
        changed.map_err(anyhow_err)
    })
    .await
}

/// Set whether Auto schedule practises a piece of the library.
#[tauri::command]
pub async fn set_piece_status(
    app: AppHandle,
    piece_id: i64,
    status: store::PieceStatus,
) -> Res<PieceStatusChange> {
    blocking(app, move |state| {
        let log = state.log()?;
        let changed = items::set_piece_status(&*log.write()?, piece_id, status);
        state.changed();
        changed.map_err(anyhow_err)
    })
    .await
}

/// A repertoire piece's score and segments, before it is added.
#[tauri::command]
pub async fn preview_piece(app: AppHandle, id: String) -> Res<PieceView> {
    blocking(app, move |_| piece_view(&id).map_err(anyhow_err)).await
}

#[tauri::command]
pub async fn get_segment(app: AppHandle, id: i64) -> Res<SegmentView> {
    blocking(app, move |state| {
        let log = state.log()?;
        let st = log.read()?;
        segment_view(&st, id).map_err(anyhow_err)
    })
    .await
}

#[tauri::command]
pub async fn midi_ports(app: AppHandle) -> Res<Ports> {
    blocking(app, |_| {
        #[cfg(feature = "live")]
        {
            Ok(Ports {
                inputs: midi_io::live::list_inputs().map_err(anyhow_err)?,
                outputs: midi_io::live::list_outputs().map_err(anyhow_err)?,
                // Without a list, the system's own choice can still be used.
                microphones: hearing::live::list_microphones().unwrap_or_default(),
            })
        }
        #[cfg(not(feature = "live"))]
        Err("this build has no live MIDI support".into())
    })
    .await
}

#[tauri::command]
pub async fn start_take(app: AppHandle, req: TakeRequest) -> Res<()> {
    blocking(app.clone(), move |state| start(app, state, req)).await
}

fn start(app: AppHandle, state: &AppState, req: TakeRequest) -> Res<()> {
    // Claim `running` and let go of it at once: `stop_take` runs on the
    // main thread and must not wait while the segment is read. Stopping
    // before the take is under way stops it as soon as it starts.
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut running = lock(&state.running);
        if running.is_some() {
            return Err("a take is already being recorded".into());
        }
        *running = Some(stop.clone());
    }
    let guard = TakeGuard { app: app.clone() };
    // The take is saved in the log it starts in.
    let log = state.log()?;
    let l = load_segment(&*log.read()?, req.segment).map_err(anyhow_err)?;
    let target =
        pipeline::valid_tempo(req.tempo.unwrap_or(l.row.target_bpm)).map_err(anyhow_err)?;
    let cue = practice::cue::cue(&l, target, req.count_in);
    let keys = if req.keyboard {
        let (tx, rx) = mpsc::channel();
        *lock(&state.keys) = Some(tx);
        Some(rx)
    } else {
        None
    };
    std::thread::Builder::new()
        .name("take".into())
        .spawn(move || {
            let result = record_and_save(&app, &log, &req, l, &cue, target, stop, keys);
            drop(guard);
            match result {
                Ok(saved) => {
                    let _ = app.emit("take:saved", saved);
                }
                Err(e) => {
                    let _ = app.emit("take:error", format!("{e:#}"));
                }
            }
        })
        .map_err(|e| format!("could not start the take: {e}"))?;
    Ok(())
}

type Sink = practice::capture::Sink;

#[allow(clippy::too_many_arguments)]
fn record_and_save(
    app: &AppHandle,
    log: &Log,
    req: &TakeRequest,
    loaded: pipeline::Loaded,
    cue: &practice::cue::Cue,
    target: f64,
    stop: Arc<AtomicBool>,
    keys: Option<practice::capture::Keys>,
) -> anyhow::Result<Saved> {
    use practice::capture::CaptureEvent;
    use practice::pipeline::TakeSettings;
    let sink_app = app.clone();
    let sink: Sink = Arc::new(move |e: CaptureEvent| {
        let _ = sink_app.emit("take:event", e);
    });
    let (raw, source) = match keys {
        Some(keys) => (
            practice::capture::record_virtual(
                cue,
                &req.capture,
                "computer keyboard",
                // The window plays the notes and clicks itself unless a
                // MIDI output is chosen.
                false,
                keys,
                stop,
                sink,
            )?,
            "keyboard",
        ),
        None if req.microphone => (
            record_microphone(&loaded, cue, req, stop, sink)?,
            "microphone",
        ),
        None => (record_midi(cue, &req.capture, stop, sink)?, "live"),
    };
    let settings = TakeSettings {
        // A wait-mode take is guided: never a cold attempt.
        cold: req.cold && !req.capture.wait,
        tempo: Some(target),
        thresholds: Default::default(),
        // Wait mode (`req.capture.wait`) saves an ungraded wait take.
        guidance: req.capture.guidance(),
        source: source.into(),
    };
    // Evaluated before the log is taken, so the window can read it
    // meanwhile.
    let evaluated = pipeline::evaluate_for_saving(loaded, raw, &settings)?;
    let saved = {
        let mut st = log.write().map_err(|e| anyhow::anyhow!("{e}"))?;
        pipeline::record_evaluated(&mut st, evaluated, &settings)
    };
    app.state::<AppState>().changed();
    Ok(Saved::from(&saved?))
}

#[cfg(feature = "live")]
fn record_midi(
    cue: &practice::cue::Cue,
    settings: &CaptureSettings,
    stop: Arc<AtomicBool>,
    sink: Sink,
) -> anyhow::Result<midi_io::RawTake> {
    practice::capture::record(cue, settings, stop, sink)
}

#[cfg(not(feature = "live"))]
fn record_midi(
    _: &practice::cue::Cue,
    _: &CaptureSettings,
    _: Arc<AtomicBool>,
    _: Sink,
) -> anyhow::Result<midi_io::RawTake> {
    anyhow::bail!("this build has no live MIDI support; the computer keyboard still works")
}

#[cfg(feature = "live")]
fn record_microphone(
    loaded: &pipeline::Loaded,
    cue: &practice::cue::Cue,
    req: &TakeRequest,
    stop: Arc<AtomicBool>,
    sink: Sink,
) -> anyhow::Result<midi_io::RawTake> {
    let name = req.microphone_name.as_deref();
    practice::capture::record_microphone(loaded, cue, &req.capture, name, stop, sink)
}

#[cfg(not(feature = "live"))]
fn record_microphone(
    _: &pipeline::Loaded,
    _: &practice::cue::Cue,
    _: &TakeRequest,
    _: Arc<AtomicBool>,
    _: Sink,
) -> anyhow::Result<midi_io::RawTake> {
    anyhow::bail!("this build cannot use the microphone; the computer keyboard still works")
}

/// A MIDI message from the window's virtual piano, stamped as it arrives.
/// Ignored when no take from the computer keyboard is being recorded.
#[tauri::command]
pub fn virtual_midi(state: State<AppState>, bytes: Vec<u8>) -> Res<()> {
    let at = Instant::now();
    if let Some(tx) = lock(&state.keys).as_ref() {
        let _ = tx.send((at, bytes));
    }
    Ok(())
}

#[tauri::command]
pub fn stop_take(state: State<AppState>) -> Res<()> {
    if let Some(stop) = lock(&state.running).as_ref() {
        stop.store(true, Ordering::SeqCst);
    }
    Ok(())
}

/// The latest takes of a segment, newest first.
#[tauri::command]
pub async fn takes(app: AppHandle, segment: i64) -> Res<Vec<TakeSummary>> {
    blocking(app, move |state| {
        app::takes(&*state.log()?.read()?, segment).map_err(anyhow_err)
    })
    .await
}

#[tauri::command]
pub async fn take_result(app: AppHandle, take_id: i64) -> Res<TakeResult> {
    blocking(app, move |state| {
        app::take_result(&*state.log()?.read()?, take_id).map_err(anyhow_err)
    })
    .await
}

/// Save the player's grade of a take's report, as a new snapshot. The
/// window calls it only when the player corrects the grade (or undoes a
/// correction); a report left alone saves nothing.
#[tauri::command]
pub async fn review_take(app: AppHandle, take_id: i64, rating: Option<Rating>) -> Res<Review> {
    blocking(app, move |state| {
        let log = state.log()?;
        let review = app::review_take(&*log.write()?, take_id, rating);
        state.changed();
        review.map_err(anyhow_err)
    })
    .await
}

/// Write a take's report to a text file for further analysis: the take's
/// settings, the player's comment and grade, the full evaluation and the
/// captured MIDI (see `practice::take_report`). A grade the player gives in
/// the report is saved with `review_take` first, as any correction is.
#[tauri::command]
pub async fn report_take(app: AppHandle, take_id: i64, comment: String) -> Res<ReportSaved> {
    blocking(app, move |state| {
        let log = state.log()?;
        let st = log.read()?;
        let name = log.name(&st).map_err(anyhow_err)?;
        take_report::save(
            &st,
            &log.reports_dir(),
            take_id,
            &log.report_tag(),
            &name,
            &comment,
        )
        .map_err(anyhow_err)
    })
    .await
}

/// Open the folder of take reports in the system's file manager.
#[tauri::command]
pub async fn open_reports(app: AppHandle) -> Res<()> {
    blocking(app, |state| {
        let dir = state.log()?.reports_dir();
        std::fs::create_dir_all(&dir).map_err(err)?;
        let opener = if cfg!(target_os = "windows") {
            "explorer"
        } else if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        let mut child = std::process::Command::new(opener)
            .arg(&dir)
            .spawn()
            .map_err(|e| format!("opening {}: {e}", dir.display()))?;
        // Reaped once it exits, so no process is left behind per click.
        std::thread::spawn(move || child.wait());
        Ok(())
    })
    .await
}

fn list_profiles(log: &Log) -> Res<Profiles> {
    list_profiles_of(log).map_err(anyhow_err)
}

fn list_profiles_of(log: &Log) -> anyhow::Result<Profiles> {
    Ok(match &log.profile {
        Some((dir, p)) => Profiles {
            current: Some(p.id.clone()),
            profiles: profiles::list(dir)?,
        },
        None => Profiles {
            current: None,
            profiles: vec![Profile {
                id: String::new(),
                name: log.name(&*log.read().map_err(anyhow::Error::msg)?)?,
                path: log.path.clone(),
            }],
        },
    })
}

#[tauri::command]
pub async fn profiles(app: AppHandle) -> Res<Profiles> {
    blocking(app, |state| list_profiles(&*state.log()?)).await
}

/// Open another profile's log, unless a take is being recorded (it is saved
/// in the log it started in).
fn open_profile(
    state: &AppState,
    pick: impl FnOnce(&Path) -> anyhow::Result<Profile>,
) -> Res<Profiles> {
    const TAKE_UNDER_WAY: &str = "Stop the take before changing profile.";
    if lock(&state.running).is_some() {
        return Err(TAKE_UNDER_WAY.into());
    }
    let Some((dir, _)) = state.log()?.profile.clone() else {
        return Err("PIANO_DB names the event log, so there are no other profiles.".into());
    };
    // The other log is opened (and brought up to date) with nothing held,
    // so `stop_take` and the commands reading the open log are not kept
    // waiting.
    let p = pick(&dir).map_err(anyhow_err)?;
    let opened = Arc::new(Log::profile(dir, p).map_err(anyhow_err)?);
    // Swapped in only if no take started meanwhile; `running` is held
    // until the swap is done, so none starts in the old log after it.
    {
        let running = lock(&state.running);
        if running.is_some() {
            return Err(TAKE_UNDER_WAY.into());
        }
        // The library sent, and the session, were the other profile's (one
        // under way stays kept in that profile). Taken in the order of
        // `library_of`: the kept library, then the log, then the session.
        let mut library = lock(&state.library);
        let mut log = state.log.write().map_err(err)?;
        *log = opened.clone();
        *library = None;
        *lock(&state.session) = None;
    }
    list_profiles(&opened)
}

#[tauri::command]
pub async fn switch_profile(app: AppHandle, id: String) -> Res<Profiles> {
    blocking(app, move |state| {
        open_profile(state, |dir| profiles::get(dir, &id))
    })
    .await
}

/// Make a profile, with nothing added yet, and open it.
#[tauri::command]
pub async fn create_profile(app: AppHandle, name: String) -> Res<Profiles> {
    blocking(app, move |state| {
        open_profile(state, |dir| profiles::create(dir, &name))
    })
    .await
}

/// Rename a profile. The open one's name is read from its log, so it shows
/// straight away.
#[tauri::command]
pub async fn rename_profile(app: AppHandle, id: String, name: String) -> Res<Profiles> {
    blocking(app, move |state| {
        let log = state.log()?;
        let Some((dir, open)) = &log.profile else {
            return Err("PIANO_DB names the event log, so it has no profile to rename.".into());
        };
        // The open profile's name goes through its own writer: no second
        // one beside it.
        let renamed = if open.id == id {
            profiles::rename_in(dir, &id, &name, Some(&*log.write()?))
        } else {
            profiles::rename(dir, &id, &name)
        };
        state.changed();
        renamed.map_err(anyhow_err)?;
        list_profiles(&log)
    })
    .await
}

/// Now, and the practice day it falls in (rolling at 4 a.m. like the log):
/// the one place the window's Auto schedule reads the clock.
fn at_now() -> learner::At {
    learner::At::local(chrono::Local::now())
}

/// The Auto-schedule home screen: repertoire health and weekly minutes.
#[tauri::command]
pub async fn auto_home(app: AppHandle) -> Res<Home> {
    blocking(app, |state| {
        let log = state.log()?;
        let st = log.read()?;
        let l = schedule::load(&st, at_now()).map_err(anyhow_err)?;
        schedule::home(&st, &l).map_err(anyhow_err)
    })
    .await
}

/// Start an Auto-schedule session of `minutes`, in place of any under way.
/// It is kept in the profile, so quitting the app does not lose it.
#[tauri::command]
pub async fn session_start(app: AppHandle, minutes: f64) -> Res<SessionView> {
    blocking(app, move |state| {
        // The log before the session: a profile switch takes them in that
        // order too.
        let log = state.log()?;
        let mut session = state.session.lock().map_err(err)?;
        let st = log.write()?;
        let at = at_now();
        let mut s = AutoSession::start(&st, at, minutes).map_err(anyhow_err)?;
        let view = s.view(&st, at).map_err(anyhow_err)?;
        s.save(&st).map_err(anyhow_err)?;
        *session = Some(s);
        Ok(view)
    })
    .await
}

/// The session under way, if any: what to play now. One left when the app
/// quit is taken up again, if it started on this practice day.
#[tauri::command]
pub async fn session_view(app: AppHandle) -> Res<Option<SessionView>> {
    blocking(app, |state| {
        let log = state.log()?;
        let mut session = state.session.lock().map_err(err)?;
        let st = log.read()?;
        let at = at_now();
        if session.is_none() {
            *session = AutoSession::resume(&st, at);
        }
        let Some(s) = session.as_mut() else {
            return Ok(None);
        };
        s.view(&st, at).map(Some).map_err(anyhow_err)
    })
    .await
}

/// A take saved, or an escape hatch: `Next item`, a step up or down or a
/// variant picked, a target tempo, an archive, an extra.
#[tauri::command]
pub async fn session_act(app: AppHandle, action: Action) -> Res<SessionView> {
    blocking(app, move |state| {
        let log = state.log()?;
        let view = {
            let mut session = state.session.lock().map_err(err)?;
            let s = session
                .as_mut()
                .ok_or("No Auto-schedule session is under way.")?;
            // A tempo, an archive and a skip are written, and the session
            // is kept: the writer's connection.
            let st = log.write()?;
            let view = s.act(&st, at_now(), action).map_err(anyhow_err);
            view.and_then(|v| s.save(&st).map(|()| v).map_err(anyhow_err))
        };
        // A tempo or an archive changes the library. The session is let go
        // of first: `library` is taken before it.
        state.changed();
        view
    })
    .await
}

/// End the session under way.
#[tauri::command]
pub async fn session_finish(app: AppHandle) -> Res<()> {
    blocking(app, |state| {
        let log = state.log()?;
        let mut session = state.session.lock().map_err(err)?;
        *session = None;
        let st = log.write()?;
        AutoSession::forget(&st).map_err(anyhow_err)
    })
    .await
}
