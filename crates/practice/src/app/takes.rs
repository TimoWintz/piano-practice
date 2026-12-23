//! Takes as the window asks for and shows them: recording one, its summary
//! and result, and the player's review of its grade.

use crate::capture::CaptureSettings;
use crate::labels::Annotated;
use crate::pipeline::{self, load_segment, SavedTake};
use crate::report::{self, ReportContext, ReportView};
use anyhow::{anyhow, bail, Result};
use eval::{Evaluation, Rating};
use serde::{Deserialize, Serialize};
use store::{ReviewRow, Store};
use ts_rs::TS;

/// A take the window asks for.
#[derive(Clone, Debug, Deserialize, TS)]
pub struct TakeRequest {
    pub segment: i64,
    /// Play on the computer keyboard (the window's virtual piano) instead of
    /// the MIDI piano, to try things out.
    #[serde(default)]
    pub keyboard: bool,
    /// Listen to the piano with a microphone instead of MIDI, for a piano
    /// without it.
    #[serde(default)]
    pub microphone: bool,
    /// Which microphone; `None` takes the system's own choice.
    #[serde(default)]
    pub microphone_name: Option<String>,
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
    pub mode: store::TakeMode,
    pub guidance: store::Guidance,
    pub target_bpm: f64,
    /// The latest evaluation's grade, `ungraded`, or none without one.
    pub grade: Option<String>,
    pub cold_review: bool,
}

pub fn take_summary(st: &Store, t: &store::TakeRow) -> Result<TakeSummary> {
    Ok(summary_of(t, st.take_grade(t.id)?.as_ref()))
}

/// A take's summary, given its latest evaluation's grade.
fn summary_of(t: &store::TakeRow, latest: Option<&store::TakeGrade>) -> TakeSummary {
    TakeSummary {
        id: t.id,
        segment_id: t.segment_id,
        recorded_at: t.recorded_at.clone(),
        practice_day: t.practice_day.clone(),
        mode: t.mode,
        guidance: t.guidance,
        target_bpm: t.target_bpm,
        grade: latest.map(|e| e.rating.clone().unwrap_or_else(|| "ungraded".into())),
        cold_review: latest.is_some_and(|e| e.cold_review),
    }
}

/// The latest takes of a segment, newest first.
pub fn takes(st: &Store, segment: i64) -> Result<Vec<TakeSummary>> {
    let mut rows = st.takes(Some(segment))?;
    rows.sort_by_key(|t| std::cmp::Reverse(t.id));
    rows.truncate(20);
    let grades = st.take_grades(segment)?;
    Ok(rows
        .iter()
        .map(|t| summary_of(t, grades.get(&t.id)))
        .collect())
}

/// The player's review of a take's report: the grade they would give it.
/// Leaving the report alone saves none.
#[derive(Clone, Debug, Serialize, TS)]
pub struct Review {
    /// The player's grade: the evaluator's unless corrected.
    pub rating: Rating,
    /// Whether it differs from the grade the player was shown.
    pub corrected: bool,
}

#[derive(Clone, Debug, Serialize, TS)]
pub struct TakeResult {
    pub take: TakeSummary,
    pub headline: String,
    pub evaluation: Evaluation,
    /// The plain-text report, as `piano show` prints it.
    pub report: String,
    /// The report as the window shows it, on the score and beside it.
    pub view: ReportView,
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
        if row.mode == store::TakeMode::Cold {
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
    let view = report::report_view(&l.score, &l.segment, &e);
    let review = match st.review(take_id)? {
        Some(row) => {
            let shown = evals
                .iter()
                .find(|ev| ev.id == row.evaluation_id)
                .and_then(|ev| ev.record.rating.as_deref())
                .or(latest.record.rating.as_deref());
            Some(review_of(&row.rating, shown)?)
        }
        None => None,
    };
    Ok(TakeResult {
        take: take_summary(st, &row)?,
        headline,
        evaluation: e,
        report,
        view,
        review,
    })
}

fn review_of(rating_given: &str, shown: Option<&str>) -> Result<Review> {
    Ok(Review {
        corrected: shown != Some(rating_given),
        rating: rating(rating_given)?,
    })
}

/// Save the player's grade of a take's report, as a new snapshot. The
/// window calls it only when the player corrects the grade (or undoes a
/// correction); a report left alone saves nothing. A `None` rating agrees
/// with the evaluator's.
pub fn review_take(st: &Store, take_id: i64, rating: Option<Rating>) -> Result<Review> {
    let evals = st.evaluations(take_id)?;
    let latest = evals
        .last()
        .ok_or_else(|| anyhow!("take {take_id} has no evaluation"))?;
    let Some(shown) = latest.record.rating.clone() else {
        bail!("take {take_id} is ungraded, so there is nothing to review");
    };
    let e = pipeline::from_record(&latest.record)?;
    let events: Vec<Annotated> = e.findings.iter().map(Annotated::from_finding).collect();
    let row = ReviewRow {
        take_id,
        evaluation_id: latest.id,
        created_at: pipeline::now(),
        rating: rating.map_or_else(|| shown.clone(), |r| r.as_str().to_string()),
        events: serde_json::to_string(&events)?,
    };
    st.insert_review(&row)?;
    review_of(&row.rating, Some(&shown))
}
