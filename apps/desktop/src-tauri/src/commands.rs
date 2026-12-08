//! Commands the window calls, and the take running in the background.
//!
//! A take runs on its own thread: the count-in and capture events go to the
//! window as `take:event`, then the take is evaluated and saved, and the
//! window gets `take:saved` (or `take:error`). The window shows the report
//! straight away, and the player can correct the grade or the findings
//! (`review_take`).

use practice::capture::CaptureSettings;
use practice::catalogue::{self, Entry};
use practice::labels::{review_events, Annotated, KINDS};
use practice::pipeline::{self, load_segment};
use practice::profiles::{self, Profile};
use practice::repertoire;
use practice::report::{self, ReportContext};
use practice::view::{piece_view, segment_view, PieceView, SegmentView};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Instant;
use store::{ReviewRow, Store};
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
    /// The repertoire, with what each score says about its piece and the
    /// score's revision.
    pub pieces: Vec<(Entry, String)>,
    /// Stop flag of the take being recorded, if any.
    pub running: Mutex<Option<Arc<AtomicBool>>>,
    /// Where the window's virtual piano sends its notes, while a take from
    /// the computer keyboard is recorded.
    pub keys: Mutex<Option<KeySender>>,
}

impl AppState {
    pub fn new(log: Log) -> anyhow::Result<AppState> {
        let pieces = catalogue::catalogue()?
            .into_iter()
            .map(|e| {
                let rev = e.revision.clone();
                (e, rev)
            })
            .collect();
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

#[derive(Serialize)]
pub struct SegmentSummary {
    id: i64,
    /// `segment`, or another kind of item.
    item_type: store::ItemType,
    /// For a hand or tempo variant, the segment it was made from.
    parent_id: Option<i64>,
    name: String,
    spec: String,
    target_bpm: f64,
    /// `both`, `right` or `left`.
    hands: score::Hands,
    /// Tempo as a share of the base segment's, in percent.
    tempo_percent: u32,
    /// The segment's place in the unfolded score.
    unfolded_start: usize,
    unfolded_end: usize,
    takes: usize,
    /// Id of the latest take: ids grow, so the highest across a segment's
    /// variants is the one practised last.
    last_take: Option<i64>,
    /// Grade of the latest take (`ungraded` if it was not graded).
    last: Option<String>,
}

#[derive(Serialize)]
pub struct LibraryPiece {
    /// Repertoire id, or `None` for a score imported with the CLI.
    id: Option<String>,
    title: String,
    composer: Option<String>,
    level: Option<u8>,
    licence: Option<String>,
    /// The set it comes from, for a repertoire piece that has one.
    collection: Option<String>,
    /// Curated and read from the score (see `practice::catalogue`).
    tags: Vec<String>,
    bars: Option<usize>,
    /// `2/4`, or `3/4, 4/4` when it changes.
    time: Option<String>,
    /// Target tempo in quarter notes per minute.
    tempo: Option<f64>,
    added: bool,
    segments: Vec<SegmentSummary>,
}

#[derive(Serialize)]
pub struct Library {
    db_path: String,
    /// The name of the profile whose pieces these are.
    profile: String,
    pieces: Vec<LibraryPiece>,
}

fn summaries(
    stats: &std::collections::HashMap<i64, store::SegmentTakeStats>,
    rows: Vec<store::SegmentRow>,
) -> Vec<SegmentSummary> {
    rows.into_iter()
        .map(|r| {
            let st = stats.get(&r.id);
            SegmentSummary {
                id: r.id,
                item_type: r.item_type,
                parent_id: r.parent_id,
                name: r.name,
                spec: r.spec,
                target_bpm: r.target_bpm,
                hands: r.hands,
                tempo_percent: r.tempo_percent,
                unfolded_start: r.unfolded_start,
                unfolded_end: r.unfolded_end,
                takes: st.map_or(0, |s| s.takes),
                last_take: st.and_then(|s| s.last_take),
                last: st.and_then(|s| s.last_grade.clone()),
            }
        })
        .collect()
}

#[tauri::command]
pub fn library(state: State<AppState>) -> Res<Library> {
    let st = state.log.lock().map_err(err)?;
    // Archived segments, and the variants of an archived segment, are kept
    // in the log but no longer offered.
    let all: Vec<_> = st
        .segments()
        .map_err(anyhow_err)?
        .into_iter()
        .filter(|s| !s.archived)
        .collect();
    let stats = st.segment_take_stats().map_err(anyhow_err)?;
    let score_titles = st.score_titles().map_err(anyhow_err)?;
    let library_pieces = st.pieces().map_err(anyhow_err)?;
    let in_library: std::collections::HashSet<&str> = library_pieces
        .iter()
        .map(|p| p.score_revision.as_str())
        .collect();
    let mut pieces = Vec::new();
    for (
        Entry {
            piece: p, facts, ..
        },
        current,
    ) in &state.pieces
    {
        // A piece added before its score was rebuilt stays under the
        // revision it was added with.
        let added = repertoire::revisions_of(p)
            .map_err(anyhow_err)?
            .into_iter()
            .find(|rev| in_library.contains(rev.as_str()));
        let rev = added.as_ref().unwrap_or(current);
        let rows: Vec<_> = all
            .iter()
            .filter(|s| &s.score_revision == rev)
            .cloned()
            .collect();
        pieces.push(LibraryPiece {
            id: Some(p.id.clone()),
            title: p.title.clone(),
            composer: Some(p.composer.clone()),
            level: Some(p.level),
            licence: Some(p.licence.clone()),
            collection: p.collection.clone(),
            tags: facts.tags.clone(),
            bars: Some(facts.bars),
            time: Some(facts.time.clone()),
            tempo: Some(p.tempo),
            added: added.is_some(),
            segments: summaries(&stats, rows),
        });
    }
    // Pieces imported with the CLI, in the order they were added, even with
    // no segments yet or all of them archived.
    let mut others: Vec<String> = Vec::new();
    for p in &library_pieces {
        if repertoire::find(&p.score_revision)
            .map_err(anyhow_err)?
            .is_none()
        {
            others.push(p.score_revision.clone());
        }
    }
    for rev in others {
        let title = score_titles.get(&rev).cloned().unwrap_or_default();
        let rows: Vec<_> = all
            .iter()
            .filter(|s| s.score_revision == rev)
            .cloned()
            .collect();
        pieces.push(LibraryPiece {
            id: None,
            title,
            composer: None,
            level: None,
            licence: None,
            collection: None,
            tags: Vec::new(),
            bars: None,
            time: None,
            tempo: None,
            added: true,
            segments: summaries(&stats, rows),
        });
    }
    Ok(Library {
        db_path: st.path.display().to_string(),
        profile: st.name().map_err(anyhow_err)?,
        pieces,
    })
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

#[derive(Serialize)]
pub struct Ports {
    inputs: Vec<String>,
    outputs: Vec<String>,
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

#[derive(Deserialize)]
pub struct TakeRequest {
    segment: i64,
    /// Play on the computer keyboard (the window's virtual piano) instead of
    /// the MIDI piano, to try things out.
    #[serde(default)]
    keyboard: bool,
    #[serde(default)]
    cold: bool,
    tempo: Option<f64>,
    #[serde(default = "one")]
    count_in: u32,
    #[serde(flatten)]
    capture: CaptureSettings,
}

fn one() -> u32 {
    1
}

#[derive(Clone, Serialize)]
struct Saved {
    take_id: i64,
    graded: bool,
    cold_review: bool,
    /// Why a take meant as cold does not count as the day's cold review.
    cold_note: Option<String>,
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
    Ok(Saved {
        take_id: saved.take_id,
        graded: saved.evaluation.outcome.rating().is_some(),
        cold_review: saved.cold_review,
        cold_note: saved.cold_note.map(String::from),
    })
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

#[derive(Serialize)]
pub struct TakeSummary {
    id: i64,
    segment_id: i64,
    recorded_at: String,
    practice_day: String,
    mode: String,
    guidance: String,
    target_bpm: f64,
    grade: Option<String>,
    cold_review: bool,
    labelled: bool,
}

fn summary(st: &Store, t: &store::TakeRow) -> anyhow::Result<TakeSummary> {
    let evals = st.evaluations(t.id)?;
    let latest = evals.last();
    Ok(TakeSummary {
        id: t.id,
        segment_id: t.segment_id,
        recorded_at: t.recorded_at.clone(),
        practice_day: t.practice_day.clone(),
        mode: t.mode.clone(),
        guidance: t.guidance.clone(),
        target_bpm: t.target_bpm,
        grade: latest.map(|e| e.record.rating.clone().unwrap_or_else(|| "ungraded".into())),
        cold_review: latest.is_some_and(|e| e.record.cold_review),
        labelled: st.label(t.id)?.is_some() || st.review(t.id)?.is_some(),
    })
}

/// The latest takes of a segment, newest first.
#[tauri::command]
pub fn takes(state: State<AppState>, segment: i64) -> Res<Vec<TakeSummary>> {
    let st = state.log.lock().map_err(err)?;
    let mut rows = st.takes(Some(segment)).map_err(anyhow_err)?;
    rows.sort_by_key(|t| std::cmp::Reverse(t.id));
    rows.truncate(20);
    rows.iter()
        .map(|t| summary(&st, t).map_err(anyhow_err))
        .collect()
}

#[derive(Serialize)]
pub struct Label {
    rating: String,
    events: Vec<Annotated>,
    held_out: bool,
}

#[derive(Serialize)]
pub struct TakeResult {
    take: TakeSummary,
    headline: String,
    evaluation: eval::Evaluation,
    /// The plain-text report, as `piano show` prints it.
    report: String,
    /// A label from before reviews, given blind.
    label: Option<Label>,
    review: Option<Review>,
}

#[tauri::command]
pub fn take_result(state: State<AppState>, take_id: i64) -> Res<TakeResult> {
    let st = state.log.lock().map_err(err)?;
    let row = st.take_row(take_id).map_err(anyhow_err)?;
    let evals = st.evaluations(take_id).map_err(anyhow_err)?;
    let latest = evals
        .last()
        .ok_or_else(|| format!("take {take_id} has no evaluation"))?;
    let e = pipeline::from_record(&latest.record).map_err(anyhow_err)?;
    let l = load_segment(&st, row.segment_id).map_err(anyhow_err)?;
    let headline = format!(
        "Take {take_id} · {} · {}{}",
        row.practice_day,
        if row.mode == "cold" {
            "cold attempt"
        } else {
            "practice"
        },
        if latest.record.cold_review {
            " (counts as the day's cold review)"
        } else {
            ""
        }
    );
    let report = report::render(
        &ReportContext {
            title: l.score.title.clone(),
            segment: l.label(),
            take: Some(headline.clone()),
        },
        &e,
    );
    let label = match st.label(take_id).map_err(anyhow_err)? {
        Some(lr) => Some(Label {
            rating: lr.rating,
            events: serde_json::from_str(&lr.events).map_err(err)?,
            held_out: lr.held_out,
        }),
        None => None,
    };
    let review = match st.review(take_id).map_err(anyhow_err)? {
        Some(row) => {
            let same_eval = row.evaluation_id == latest.id;
            let shown = if same_eval {
                latest.record.rating.as_deref()
            } else {
                evals
                    .iter()
                    .find(|ev| ev.id == row.evaluation_id)
                    .and_then(|ev| ev.record.rating.as_deref())
                    .or(latest.record.rating.as_deref())
            };
            let beat_tol = if same_eval { 0.0 } else { 0.5 };
            Some(review_of(row, shown, &e.findings, beat_tol)?)
        }
        None => None,
    };
    Ok(TakeResult {
        take: summary(&st, &row).map_err(anyhow_err)?,
        headline,
        evaluation: e,
        report,
        label,
        review,
    })
}

const RATINGS: [&str; 4] = ["again", "hard", "good", "easy"];

/// The player's review of a take's report: their grade, the findings they
/// marked as not a mistake (indices into the evaluation's findings) and the
/// slips the evaluator missed.
#[derive(Serialize)]
pub struct Review {
    rating: String,
    /// Whether the player changed anything: grade, findings or missed slips.
    corrected: bool,
    disputed: Vec<usize>,
    missed: Vec<Annotated>,
    held_out: bool,
}

/// The findings `disputed` points at, by matching each to one finding.
fn disputed_indices(
    disputed: &[Annotated],
    findings: &[eval::Finding],
    beat_tolerance: f64,
) -> Vec<usize> {
    let mut used = vec![false; findings.len()];
    for a in disputed {
        if let Some(i) =
            (0..findings.len()).find(|&i| !used[i] && a.matches(&findings[i], beat_tolerance))
        {
            used[i] = true;
        }
    }
    (0..findings.len()).filter(|&i| used[i]).collect()
}

fn review_of(
    row: ReviewRow,
    shown: Option<&str>,
    findings: &[eval::Finding],
    beat_tolerance: f64,
) -> Res<Review> {
    let raw_disputed: Vec<Annotated> = serde_json::from_str(&row.disputed).map_err(err)?;
    let missed: Vec<Annotated> = serde_json::from_str(&row.missed).map_err(err)?;
    let disputed = disputed_indices(&raw_disputed, findings, beat_tolerance);
    Ok(Review {
        corrected: shown != Some(row.rating.as_str())
            || !raw_disputed.is_empty()
            || !missed.is_empty(),
        rating: row.rating,
        disputed,
        missed,
        held_out: row.held_out,
    })
}

/// Save the player's corrections of a take's report, as a new snapshot.
/// The window calls it only when the player corrects something (or undoes
/// a correction); a report left alone saves nothing.
#[tauri::command]
pub fn review_take(
    state: State<AppState>,
    take_id: i64,
    rating: Option<String>,
    disputed: Vec<usize>,
    missed: Vec<Annotated>,
) -> Res<Review> {
    if let Some(r) = rating.as_deref().filter(|r| !RATINGS.contains(r)) {
        return Err(format!("unknown grade {r:?}"));
    }
    if let Some(e) = missed.iter().find(|e| !KINDS.contains(&e.kind.as_str())) {
        return Err(format!("unknown slip {:?}", e.kind));
    }
    let st = state.log.lock().map_err(err)?;
    let evals = st.evaluations(take_id).map_err(anyhow_err)?;
    let latest = evals
        .last()
        .ok_or_else(|| format!("take {take_id} has no evaluation"))?;
    let Some(shown) = latest.record.rating.clone() else {
        return Err(format!(
            "take {take_id} is ungraded, so there is nothing to review"
        ));
    };
    let e = pipeline::from_record(&latest.record).map_err(anyhow_err)?;
    let (events, not) = review_events(&e.findings, &disputed, &missed).map_err(anyhow_err)?;
    let row = ReviewRow {
        take_id,
        evaluation_id: latest.id,
        created_at: pipeline::now(),
        rating: rating.unwrap_or_else(|| shown.clone()),
        events: serde_json::to_string(&events).map_err(err)?,
        disputed: serde_json::to_string(&not).map_err(err)?,
        missed: serde_json::to_string(&missed).map_err(err)?,
        held_out: false,
    };
    let held_out = st.insert_review(&row).map_err(anyhow_err)?;
    review_of(
        ReviewRow { held_out, ..row },
        Some(&shown),
        &e.findings,
        0.0,
    )
}

#[derive(Serialize)]
pub struct Profiles {
    /// The open profile's id, or `None` when `$PIANO_DB` names the log.
    current: Option<String>,
    /// Every profile; only the open log with `$PIANO_DB`.
    profiles: Vec<Profile>,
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
