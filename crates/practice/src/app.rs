//! What the desktop window asks for and gets back: the library of pieces,
//! a take's summary and result, the player's review of it, and the
//! profiles. The Tauri commands are a thin layer over these, so they can be
//! tested without a window, and their TypeScript types are generated from
//! these (see `tests/bindings.rs`).

use crate::capture::CaptureSettings;
use crate::catalogue::Entry;
use crate::labels::{review_events, Annotated, KINDS};
use crate::pipeline::{self, load_segment, SavedTake};
use crate::profiles::Profile;
use crate::repertoire;
use crate::report::{self, ReportContext};
use anyhow::{anyhow, bail, Result};
use eval::{Evaluation, Finding, Rating};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use store::{ReviewRow, Store};
use ts_rs::TS;

#[derive(Clone, Debug, Serialize, TS)]
pub struct SegmentSummary {
    pub id: i64,
    /// `segment`, or another kind of item.
    #[ts(type = "string")]
    pub item_type: store::ItemType,
    /// For a hand or tempo variant, the segment it was made from.
    pub parent_id: Option<i64>,
    pub name: String,
    pub spec: String,
    pub target_bpm: f64,
    pub hands: score::Hands,
    /// Tempo as a share of the base segment's, in percent.
    pub tempo_percent: u32,
    /// The segment's place in the unfolded score: a segment's variants
    /// share it.
    pub unfolded_start: usize,
    pub unfolded_end: usize,
    pub takes: usize,
    /// Id of the latest take: ids grow, so the highest across a segment's
    /// variants is the one practised last.
    pub last_take: Option<i64>,
    /// Grade of the latest take (`ungraded` if it was not graded).
    pub last: Option<String>,
}

#[derive(Clone, Debug, Serialize, TS)]
pub struct LibraryPiece {
    /// Repertoire id, or `None` for a score imported with the CLI.
    pub id: Option<String>,
    pub title: String,
    pub composer: Option<String>,
    pub level: Option<u8>,
    pub licence: Option<String>,
    /// The set it comes from, for a repertoire piece that has one.
    pub collection: Option<String>,
    /// Curated and read from the score (see `practice::catalogue`).
    pub tags: Vec<String>,
    pub bars: Option<usize>,
    /// `2/4`, or `3/4, 4/4` when it changes.
    pub time: Option<String>,
    /// Target tempo in quarter notes per minute.
    pub tempo: Option<f64>,
    pub added: bool,
    pub segments: Vec<SegmentSummary>,
}

#[derive(Clone, Debug, Serialize, TS)]
pub struct Library {
    pub db_path: String,
    /// The name of the profile whose pieces these are.
    pub profile: String,
    /// The repertoire in library order, then the scores imported with the
    /// CLI in the order they were added.
    pub pieces: Vec<LibraryPiece>,
}

fn summaries(
    stats: &HashMap<i64, store::SegmentTakeStats>,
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

/// Every piece of the repertoire (`catalogue`), added or not, and every
/// score imported into the log, with the segments the log offers in each.
pub fn library(
    st: &Store,
    catalogue: &[Entry],
    db_path: String,
    profile: String,
) -> Result<Library> {
    // Archived segments, and the variants of an archived segment, are kept
    // in the log but no longer offered.
    let all: Vec<_> = st.segments()?.into_iter().filter(|s| !s.archived).collect();
    let stats = st.segment_take_stats()?;
    let score_titles = st.score_titles()?;
    let library_pieces = st.pieces()?;
    let in_library: HashSet<&str> = library_pieces
        .iter()
        .map(|p| p.score_revision.as_str())
        .collect();
    let rows_of = |rev: &str| -> Vec<store::SegmentRow> {
        all.iter()
            .filter(|s| s.score_revision == rev)
            .cloned()
            .collect()
    };
    let mut pieces = Vec::new();
    for Entry {
        piece: p,
        facts,
        revision,
        ..
    } in catalogue
    {
        // A piece added before its score was rebuilt stays under the
        // revision it was added with.
        let added = repertoire::revisions_of(p)?
            .into_iter()
            .find(|rev| in_library.contains(rev.as_str()));
        let rev = added.as_ref().unwrap_or(revision);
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
            segments: summaries(&stats, rows_of(rev)),
        });
    }
    // Pieces imported with the CLI, in the order they were added, even with
    // no segments yet or all of them archived.
    for p in &library_pieces {
        if repertoire::find(&p.score_revision)?.is_some() {
            continue;
        }
        let rev = &p.score_revision;
        pieces.push(LibraryPiece {
            id: None,
            title: score_titles.get(rev).cloned().unwrap_or_default(),
            composer: None,
            level: None,
            licence: None,
            collection: None,
            tags: Vec::new(),
            bars: None,
            time: None,
            tempo: None,
            added: true,
            segments: summaries(&stats, rows_of(rev)),
        });
    }
    Ok(Library {
        db_path,
        profile,
        pieces,
    })
}

/// The MIDI ports the window offers.
#[derive(Clone, Debug, Serialize, TS)]
pub struct Ports {
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
}

/// A take the window asks for.
#[derive(Clone, Debug, Deserialize, TS)]
pub struct TakeRequest {
    pub segment: i64,
    /// Play on the computer keyboard (the window's virtual piano) instead of
    /// the MIDI piano, to try things out.
    #[serde(default)]
    pub keyboard: bool,
    #[serde(default)]
    pub cold: bool,
    /// Another tempo than the segment's target, for this take.
    pub tempo: Option<f64>,
    #[serde(default = "one")]
    pub count_in: u32,
    #[serde(flatten)]
    pub capture: CaptureSettings,
}

fn one() -> u32 {
    1
}

/// A take saved: the window opens its result next.
#[derive(Clone, Debug, Serialize, TS)]
pub struct Saved {
    pub take_id: i64,
    pub graded: bool,
    pub cold_review: bool,
    /// Why a take meant as cold does not count as the day's cold review.
    pub cold_note: Option<String>,
}

impl From<&SavedTake> for Saved {
    fn from(s: &SavedTake) -> Saved {
        Saved {
            take_id: s.take_id,
            graded: s.evaluation.outcome.rating().is_some(),
            cold_review: s.cold_review,
            cold_note: s.cold_note.map(String::from),
        }
    }
}

#[derive(Clone, Debug, Serialize, TS)]
pub struct TakeSummary {
    pub id: i64,
    pub segment_id: i64,
    pub recorded_at: String,
    pub practice_day: String,
    /// `cold` or `practice`.
    pub mode: String,
    pub guidance: String,
    pub target_bpm: f64,
    /// The latest evaluation's grade, `ungraded`, or none without one.
    pub grade: Option<String>,
    pub cold_review: bool,
    /// The player labelled or reviewed it.
    pub labelled: bool,
}

pub fn take_summary(st: &Store, t: &store::TakeRow) -> Result<TakeSummary> {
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
pub fn takes(st: &Store, segment: i64) -> Result<Vec<TakeSummary>> {
    let mut rows = st.takes(Some(segment))?;
    rows.sort_by_key(|t| std::cmp::Reverse(t.id));
    rows.truncate(20);
    rows.iter().map(|t| take_summary(st, t)).collect()
}

/// A label from before reviews: a grade and slips, given blind.
#[derive(Clone, Debug, Serialize, TS)]
pub struct Label {
    pub rating: Rating,
    pub events: Vec<Annotated>,
    pub held_out: bool,
}

/// The player's review of a take's report: their grade, the findings they
/// marked as not a mistake (indices into the evaluation's findings) and the
/// slips the evaluator missed. Leaving the report alone saves none.
#[derive(Clone, Debug, Serialize, TS)]
pub struct Review {
    /// The player's grade: the evaluator's unless corrected.
    pub rating: Rating,
    /// Whether the player changed anything: grade, findings or missed slips.
    pub corrected: bool,
    pub disputed: Vec<usize>,
    pub missed: Vec<Annotated>,
    pub held_out: bool,
}

#[derive(Clone, Debug, Serialize, TS)]
pub struct TakeResult {
    pub take: TakeSummary,
    pub headline: String,
    pub evaluation: Evaluation,
    /// The plain-text report, as `piano show` prints it.
    pub report: String,
    pub label: Option<Label>,
    pub review: Option<Review>,
}

fn rating(s: &str) -> Result<Rating> {
    s.parse().map_err(|e: String| anyhow!(e))
}

pub fn take_result(st: &Store, take_id: i64) -> Result<TakeResult> {
    let row = st.take_row(take_id)?;
    let evals = st.evaluations(take_id)?;
    let latest = evals
        .last()
        .ok_or_else(|| anyhow!("take {take_id} has no evaluation"))?;
    let e = pipeline::from_record(&latest.record)?;
    let l = load_segment(st, row.segment_id)?;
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
    let label = match st.label(take_id)? {
        Some(lr) => Some(Label {
            rating: rating(&lr.rating)?,
            events: serde_json::from_str(&lr.events)?,
            held_out: lr.held_out,
        }),
        None => None,
    };
    let review = match st.review(take_id)? {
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
        take: take_summary(st, &row)?,
        headline,
        evaluation: e,
        report,
        label,
        review,
    })
}

/// The findings `disputed` points at, by matching each to one finding.
fn disputed_indices(
    disputed: &[Annotated],
    findings: &[Finding],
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
    findings: &[Finding],
    beat_tolerance: f64,
) -> Result<Review> {
    let raw_disputed: Vec<Annotated> = serde_json::from_str(&row.disputed)?;
    let missed: Vec<Annotated> = serde_json::from_str(&row.missed)?;
    let disputed = disputed_indices(&raw_disputed, findings, beat_tolerance);
    Ok(Review {
        corrected: shown != Some(row.rating.as_str())
            || !raw_disputed.is_empty()
            || !missed.is_empty(),
        rating: rating(&row.rating)?,
        disputed,
        missed,
        held_out: row.held_out,
    })
}

/// Save the player's corrections of a take's report, as a new snapshot.
/// The window calls it only when the player corrects something (or undoes
/// a correction); a report left alone saves nothing. A `None` rating
/// agrees with the evaluator's.
pub fn review_take(
    st: &Store,
    take_id: i64,
    rating: Option<Rating>,
    disputed: &[usize],
    missed: Vec<Annotated>,
) -> Result<Review> {
    if let Some(e) = missed.iter().find(|e| !KINDS.contains(&e.kind.as_str())) {
        bail!("unknown slip {:?}", e.kind);
    }
    let evals = st.evaluations(take_id)?;
    let latest = evals
        .last()
        .ok_or_else(|| anyhow!("take {take_id} has no evaluation"))?;
    let Some(shown) = latest.record.rating.clone() else {
        bail!("take {take_id} is ungraded, so there is nothing to review");
    };
    let e = pipeline::from_record(&latest.record)?;
    let (events, not) = review_events(&e.findings, disputed, &missed)?;
    let row = ReviewRow {
        take_id,
        evaluation_id: latest.id,
        created_at: pipeline::now(),
        rating: rating.map_or_else(|| shown.clone(), |r| r.to_string().to_lowercase()),
        events: serde_json::to_string(&events)?,
        disputed: serde_json::to_string(&not)?,
        missed: serde_json::to_string(&missed)?,
        held_out: false,
    };
    let held_out = st.insert_review(&row)?;
    review_of(
        ReviewRow { held_out, ..row },
        Some(&shown),
        &e.findings,
        0.0,
    )
}

#[derive(Clone, Debug, Serialize, TS)]
pub struct Profiles {
    /// The open profile's id, or `None` when `$PIANO_DB` names the log.
    pub current: Option<String>,
    /// Every profile; only the open log with `$PIANO_DB`.
    pub profiles: Vec<Profile>,
}
