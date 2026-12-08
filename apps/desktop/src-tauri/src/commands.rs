//! Commands the window calls, and the take running in the background.
//!
//! A take runs on its own thread: the count-in and capture events go to the
//! window as `take:event`, then the take is evaluated and saved, and the
//! window gets `take:saved` (or `take:error`). The window shows the report
//! straight away, and the player can correct the grade or the findings
//! (`review_take`).

use eval::Rating;
use practice::app::{
    self, Library, Ports, Profiles, Review, Saved, TakeRequest, TakeResult, TakeSummary,
};
use practice::capture::CaptureSettings;
use practice::catalogue::{self, Entry, Query};
use practice::labels::Annotated;
use practice::pipeline::{self, load_segment};
use practice::profiles::{self, Profile};
use practice::repertoire;
use practice::view::{piece_view, segment_view, PieceView, SegmentView};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Instant;
use store::Store;
use tauri::{AppHandle, Emitter, Manager, State};

/// Sends the virtual piano's MIDI messages, with when each was played.
type KeySender = mpsc::Sender<(Instant, Vec<u8>)>;

/// The open event log: one profile's, or the one `$PIANO_DB` names.
pub struct Log {
    store: Store,
    path: PathBuf,
    /// Where the profiles are, and the one open; `None` with `$PIANO_DB`.
    profile: Option<(PathBuf, Profile)>,
}

impl Log {
    /// The log `$PIANO_DB` names: no other profiles.
    pub fn fixed(path: PathBuf) -> anyhow::Result<Log> {
        Ok(Log {
            store: open_store(&path)?,
            path,
            profile: None,
        })
    }

    /// A profile's log, remembered as the one to open next time.
    pub fn profile(dir: PathBuf, p: Profile) -> anyhow::Result<Log> {
        let store = open_store(&p.path)?;
        // Not being able to remember it only means opening the first
        // profile next time.
        let _ = std::fs::write(dir.join(LAST_PROFILE), &p.id);
        Ok(Log {
            store,
            path: p.path.clone(),
            profile: Some((dir, p)),
        })
    }

    /// The open profile's name, read from its log each time: the CLI may
    /// have renamed it.
    fn name(&self) -> anyhow::Result<String> {
        Ok(match self.store.profile_name()? {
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

impl std::ops::Deref for Log {
    type Target = Store;
    fn deref(&self) -> &Store {
        &self.store
    }
}

impl std::ops::DerefMut for Log {
    fn deref_mut(&mut self) -> &mut Store {
        &mut self.store
    }
}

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
    pub log: Mutex<Log>,
    /// The repertoire, with what each score says about its piece.
    pub pieces: Vec<Entry>,
    /// Stop flag of the take being recorded, if any.
    pub running: Mutex<Option<Arc<AtomicBool>>>,
    /// Where the window's virtual piano sends its notes, while a take from
    /// the computer keyboard is recorded.
    pub keys: Mutex<Option<KeySender>>,
}

impl AppState {
    pub fn new(log: Log) -> anyhow::Result<AppState> {
        let pieces = catalogue::catalogue()?;
        Ok(AppState {
            log: Mutex::new(log),
            pieces,
            running: Mutex::new(None),
            keys: Mutex::new(None),
        })
    }
}

type Res<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

fn anyhow_err(e: anyhow::Error) -> String {
    format!("{e:#}")
}

#[tauri::command]
pub fn library(state: State<AppState>) -> Res<Library> {
    let st = state.log.lock().map_err(err)?;
    let name = st.name().map_err(anyhow_err)?;
    app::library(&st, &state.pieces, st.path.display().to_string(), name).map_err(anyhow_err)
}

/// The pieces to list, as indices into `library`'s, in order. A tag the
/// library no longer has (one saved in the window) finds nothing.
#[tauri::command]
pub fn arrange_library(state: State<AppState>, query: Query) -> Res<Vec<usize>> {
    Ok(query.arrange(&library(state)?.pieces))
}

#[tauri::command]
pub fn add_piece(state: State<AppState>, id: String) -> Res<()> {
    let st = state.log.lock().map_err(err)?;
    let p = repertoire::pick(&[id], false).map_err(anyhow_err)?;
    repertoire::add_piece(&st, &p[0]).map_err(anyhow_err)?;
    Ok(())
}

/// A repertoire piece's score and segments, before it is added.
#[tauri::command]
pub fn preview_piece(id: String) -> Res<PieceView> {
    piece_view(&id).map_err(anyhow_err)
}

#[tauri::command]
pub fn get_segment(state: State<AppState>, id: i64) -> Res<SegmentView> {
    let st = state.log.lock().map_err(err)?;
    segment_view(&st, id).map_err(anyhow_err)
}

#[tauri::command]
pub fn midi_ports() -> Res<Ports> {
    #[cfg(feature = "live")]
    {
        Ok(Ports {
            inputs: midi_io::live::list_inputs().map_err(anyhow_err)?,
            outputs: midi_io::live::list_outputs().map_err(anyhow_err)?,
        })
    }
    #[cfg(not(feature = "live"))]
    Err("this build has no live MIDI support".into())
}

#[tauri::command]
pub fn start_take(app: AppHandle, state: State<AppState>, req: TakeRequest) -> Res<()> {
    let mut running = state.running.lock().map_err(err)?;
    if running.is_some() {
        return Err("a take is already being recorded".into());
    }
    let (cue, target) = {
        let st = state.log.lock().map_err(err)?;
        let l = load_segment(&st, req.segment).map_err(anyhow_err)?;
        let target =
            pipeline::valid_tempo(req.tempo.unwrap_or(l.row.target_bpm)).map_err(anyhow_err)?;
        (practice::cue::cue(&l, target, req.count_in), target)
    };
    let stop = Arc::new(AtomicBool::new(false));
    *running = Some(stop.clone());
    drop(running);
    let keys = if req.keyboard {
        let (tx, rx) = mpsc::channel();
        *state.keys.lock().map_err(err)? = Some(tx);
        Some(rx)
    } else {
        None
    };
    std::thread::spawn(move || {
        let result = record_and_save(&app, &req, &cue, target, stop, keys);
        let state = app.state::<AppState>();
        if let Ok(mut r) = state.running.lock() {
            *r = None;
        }
        if let Ok(mut k) = state.keys.lock() {
            *k = None;
        }
        match result {
            Ok(saved) => {
                let _ = app.emit("take:saved", saved);
            }
            Err(e) => {
                let _ = app.emit("take:error", format!("{e:#}"));
            }
        }
    });
    Ok(())
}

type Sink = practice::capture::Sink;

fn record_and_save(
    app: &AppHandle,
    req: &TakeRequest,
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
        None => (record_midi(cue, &req.capture, stop, sink)?, "live"),
    };
    let state = app.state::<AppState>();
    let mut st = state.log.lock().map_err(|e| anyhow::anyhow!("{e}"))?;
    let saved = pipeline::save_take(
        &mut st,
        req.segment,
        raw,
        &TakeSettings {
            cold: req.cold,
            tempo: Some(target),
            thresholds: Default::default(),
            guidance: if req.capture.metronome {
                "metronome"
            } else {
                "none"
            }
            .into(),
            source: source.into(),
        },
    )?;
    Ok(Saved::from(&saved))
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

/// A MIDI message from the window's virtual piano, stamped as it arrives.
/// Ignored when no take from the computer keyboard is being recorded.
#[tauri::command]
pub fn virtual_midi(state: State<AppState>, bytes: Vec<u8>) -> Res<()> {
    let at = Instant::now();
    if let Some(tx) = state.keys.lock().map_err(err)?.as_ref() {
        let _ = tx.send((at, bytes));
    }
    Ok(())
}

#[tauri::command]
pub fn stop_take(state: State<AppState>) -> Res<()> {
    if let Some(stop) = state.running.lock().map_err(err)?.as_ref() {
        stop.store(true, Ordering::SeqCst);
    }
    Ok(())
}

/// The latest takes of a segment, newest first.
#[tauri::command]
pub fn takes(state: State<AppState>, segment: i64) -> Res<Vec<TakeSummary>> {
    app::takes(&*state.log.lock().map_err(err)?, segment).map_err(anyhow_err)
}

#[tauri::command]
pub fn take_result(state: State<AppState>, take_id: i64) -> Res<TakeResult> {
    app::take_result(&*state.log.lock().map_err(err)?, take_id).map_err(anyhow_err)
}

/// Save the player's corrections of a take's report, as a new snapshot.
#[tauri::command]
pub fn review_take(
    state: State<AppState>,
    take_id: i64,
    rating: Option<Rating>,
    disputed: Vec<usize>,
    missed: Vec<Annotated>,
) -> Res<Review> {
    let st = state.log.lock().map_err(err)?;
    app::review_take(&st, take_id, rating, &disputed, missed).map_err(anyhow_err)
}

fn list_profiles(log: &Log) -> anyhow::Result<Profiles> {
    Ok(match &log.profile {
        Some((dir, p)) => Profiles {
            current: Some(p.id.clone()),
            profiles: profiles::list(dir)?,
        },
        None => Profiles {
            current: None,
            profiles: vec![Profile {
                id: String::new(),
                name: log.name()?,
                path: log.path.clone(),
            }],
        },
    })
}

#[tauri::command]
pub fn profiles(state: State<AppState>) -> Res<Profiles> {
    list_profiles(&*state.log.lock().map_err(err)?).map_err(anyhow_err)
}

/// Open another profile's log, unless a take is being recorded (it is saved
/// in the log it started in).
fn open_profile(
    state: &AppState,
    pick: impl FnOnce(&Path) -> anyhow::Result<Profile>,
) -> Res<Profiles> {
    let running = state.running.lock().map_err(err)?;
    if running.is_some() {
        return Err("Stop the take before changing profile.".into());
    }
    let mut log = state.log.lock().map_err(err)?;
    let Some((dir, _)) = &log.profile else {
        return Err("PIANO_DB names the event log, so there are no other profiles.".into());
    };
    let dir = dir.clone();
    let p = pick(&dir).map_err(anyhow_err)?;
    *log = Log::profile(dir, p).map_err(anyhow_err)?;
    drop(running);
    list_profiles(&log).map_err(anyhow_err)
}

#[tauri::command]
pub fn switch_profile(state: State<AppState>, id: String) -> Res<Profiles> {
    open_profile(&state, |dir| profiles::get(dir, &id))
}

/// Make a profile, with nothing added yet, and open it.
#[tauri::command]
pub fn create_profile(state: State<AppState>, name: String) -> Res<Profiles> {
    open_profile(&state, |dir| profiles::create(dir, &name))
}

#[tauri::command]
pub fn rename_profile(state: State<AppState>, id: String, name: String) -> Res<Profiles> {
    let mut log = state.log.lock().map_err(err)?;
    let Some((dir, open)) = &mut log.profile else {
        return Err("PIANO_DB names the event log, so it has no profile to rename.".into());
    };
    let renamed = profiles::rename(dir, &id, &name).map_err(anyhow_err)?;
    if open.id == renamed.id {
        *open = renamed;
    }
    list_profiles(&log).map_err(anyhow_err)
}
