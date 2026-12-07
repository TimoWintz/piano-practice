//! The shared pipeline: live capture, file takes and replay all go through
//! [`evaluate_take`], and new takes are saved with [`save_take`].

use crate::history::{self, Assessment, IndirectCredit};
use anyhow::{anyhow, bail, Context, Result};
use eval::{Evaluation, Finding, Metrics, Outcome, Passage, Thresholds};
use midi_io::RawTake;
use score::{load_file, parse_musicxml, Score, Segment};
use serde::Serialize;
use std::path::Path;
use store::{EvaluationRecord, NewTake, Store, TakeExposure};

pub const DEFAULT_BPM: f64 = 80.0;

pub fn now() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
}

/// The practice day; like Anki, it rolls over at 4 a.m.
pub fn practice_day() -> String {
    (chrono::Local::now() - chrono::Duration::hours(4))
        .date_naive()
        .to_string()
}

/// A target tempo must be a positive number of quarter notes per minute.
pub fn valid_tempo(bpm: f64) -> Result<f64> {
    if bpm.is_finite() && bpm > 0.0 {
        Ok(bpm)
    } else {
        bail!("tempo must be a positive number of quarter notes per minute, not {bpm}")
    }
}

pub fn load_thresholds(path: Option<&Path>) -> Result<Thresholds> {
    match path {
        None => Ok(Thresholds::default()),
        Some(p) => {
            let text =
                std::fs::read_to_string(p).with_context(|| format!("reading {}", p.display()))?;
            serde_json::from_str(&text)
                .with_context(|| format!("parsing thresholds {}", p.display()))
        }
    }
}

/// A MusicXML path (imported on the way) or a stored revision prefix.
pub fn resolve_score(st: &Store, arg: &str) -> Result<Score> {
    let p = Path::new(arg);
    if p.exists() {
        let (score, xml) = load_file(p)?;
        let name = p.file_name().map(|n| n.to_string_lossy().to_string());
        st.put_score(&score.revision, &score.title, name.as_deref(), &xml, &now())?;
        return Ok(score);
    }
    let found = st.find_scores(arg)?;
    match found.len() {
        0 => bail!("{arg:?} is neither a file nor a stored score revision"),
        1 => stored_score(st, &found[0].0),
        _ => bail!(
            "revision prefix {arg:?} is ambiguous: {}",
            found
                .iter()
                .map(|(r, t)| format!("{} ({t})", &r[..12]))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// Re-read a score from the copy kept in the log.
pub fn stored_score(st: &Store, revision: &str) -> Result<Score> {
    let xml = st.score_xml(revision)?;
    let score = parse_musicxml(&xml)?;
    if score.revision != revision {
        bail!("stored score {revision} does not hash to its revision");
    }
    Ok(score)
}

/// An evaluation to store, with whether its take counts as a cold review
/// and the credit it gives other items (see [`crate::history`]).
pub fn to_record(
    e: &Evaluation,
    cold_review: bool,
    indirect_credit: &[IndirectCredit],
    replaces: Option<i64>,
) -> Result<EvaluationRecord> {
    let (rating, reasons, ungraded) = match &e.outcome {
        Outcome::Graded { rating, reasons } => (
            Some(rating.to_string().to_lowercase()),
            reasons.clone(),
            None,
        ),
        Outcome::Ungraded { reason } => (None, vec![], Some(reason.clone())),
    };
    Ok(EvaluationRecord {
        replaces,
        created_at: now(),
        evaluator_version: e.evaluator_version.clone(),
        thresholds: serde_json::to_string(&e.thresholds)?,
        alignment: serde_json::to_string(&e.alignment)?,
        findings: serde_json::to_string(&e.findings)?,
        metrics: serde_json::to_string(&e.metrics)?,
        passages: serde_json::to_string(&e.passages)?,
        rating,
        rating_reasons: serde_json::to_string(&reasons)?,
        ungraded_reason: ungraded,
        cold_review,
        indirect_credit: serde_json::to_string(indirect_credit)?,
    })
}

pub fn from_record(r: &EvaluationRecord) -> Result<Evaluation> {
    let outcome = match (&r.rating, &r.ungraded_reason) {
        (Some(rating), _) => Outcome::Graded {
            rating: rating.parse().map_err(|e: String| anyhow!(e))?,
            reasons: serde_json::from_str(&r.rating_reasons)?,
        },
        (None, Some(reason)) => Outcome::Ungraded {
            reason: reason.clone(),
        },
        (None, None) => bail!("evaluation has neither a rating nor a reason it is ungraded"),
    };
    Ok(Evaluation {
        evaluator_version: r.evaluator_version.clone(),
        thresholds: serde_json::from_str(&r.thresholds)?,
        alignment: serde_json::from_str(&r.alignment)?,
        findings: serde_json::from_str::<Vec<Finding>>(&r.findings)?,
        metrics: serde_json::from_str::<Metrics>(&r.metrics)?,
        passages: serde_json::from_str::<Vec<Passage>>(&r.passages)?,
        outcome,
    })
}

/// Everything needed to evaluate takes of a stored segment.
pub struct Loaded {
    pub score: Score,
    pub segment: Segment,
    pub row: store::SegmentRow,
}

impl Loaded {
    /// `segment 3 "Minuet, A section", bars 1–8, first time`
    pub fn label(&self) -> String {
        format!(
            "segment {} \"{}\", {}",
            self.row.id,
            self.row.name,
            self.segment.describe(&self.score)
        )
    }
}

pub fn load_segment(st: &Store, id: i64) -> Result<Loaded> {
    let row = st.segment(id)?;
    let score = stored_score(st, &row.score_revision)?;
    if row.unfolded_end >= score.unfolded.len() {
        bail!("segment {id} lies outside its score");
    }
    let segment = Segment {
        spec: row.spec.clone(),
        start: row.unfolded_start,
        end: row.unfolded_end,
        hands: row.hands,
    };
    Ok(Loaded {
        score,
        segment,
        row,
    })
}

pub fn evaluate_take(l: &Loaded, raw: &RawTake, target_bpm: f64, th: &Thresholds) -> Evaluation {
    let expected = l.segment.expected_notes(&l.score);
    eval::evaluate(&expected, raw, target_bpm, th)
}

/// How a new take is to be saved.
#[derive(Clone, Debug, Default)]
pub struct TakeSettings {
    /// Meant as a cold review attempt.
    pub cold: bool,
    /// Target tempo for this take (default: the segment's).
    pub tempo: Option<f64>,
    pub thresholds: Thresholds,
    /// `none`, or the guidance given during the take (`metronome`).
    pub guidance: String,
    /// Where the take came from: `live` or a file name.
    pub source: String,
}

/// A take just saved to the log, with its evaluation.
#[derive(Clone, Debug, Serialize)]
pub struct SavedTake {
    pub take_id: i64,
    pub eval_id: i64,
    pub day: String,
    pub target_bpm: f64,
    pub cold: bool,
    pub cold_review: bool,
    /// Why a take meant as cold does not count as today's cold review.
    pub cold_note: Option<&'static str>,
    pub evaluation: Evaluation,
}

impl SavedTake {
    /// `Take 7 · 2026-11-30 · cold attempt (counts as today's cold review)`
    pub fn headline(&self) -> String {
        format!(
            "Take {} · {} · {}{}",
            self.take_id,
            self.day,
            if self.cold {
                "cold attempt"
            } else {
                "practice"
            },
            match (self.cold_review, self.cold_note) {
                (true, _) => " (counts as today's cold review)".to_string(),
                (false, Some(n)) => format!(" (not a cold review: {n})"),
                (false, None) => String::new(),
            }
        )
    }
}

/// Evaluate a take, decide whether it is a cold review, and append it with
/// its evaluation to the log.
pub fn save_take(
    st: &mut Store,
    segment_id: i64,
    raw: RawTake,
    s: &TakeSettings,
) -> Result<SavedTake> {
    let l = load_segment(st, segment_id)?;
    let target = valid_tempo(s.tempo.unwrap_or(l.row.target_bpm))?;
    let e = evaluate_take(&l, &raw, target, &s.thresholds);
    let day = practice_day();
    let recorded_at = now();
    let mode = if s.cold { "cold" } else { "practice" };
    // The take among the day's others, before it is saved.
    let mut takes = st.take_exposures(Some((&l.row.score_revision, &day)))?;
    takes.push(TakeExposure {
        take_id: i64::MAX,
        segment_id,
        score_revision: l.row.score_revision.clone(),
        practice_day: day.clone(),
        recorded_at: recorded_at.clone(),
        mode: mode.into(),
        guidance: s.guidance.clone(),
        hands: l.row.hands,
        passages: serde_json::to_string(&e.passages)?,
        rating: e.outcome.rating().map(|r| r.to_string().to_lowercase()),
    });
    let Assessment {
        cold_review,
        cold_note,
        indirect_credit,
    } = history::assess(st, &l.score, &takes, i64::MAX)?;
    let (take_id, eval_id) = st.insert_take_with_evaluation(
        &NewTake {
            segment: &l.row,
            recorded_at: &recorded_at,
            practice_day: &day,
            mode,
            guidance: &s.guidance,
            target_bpm: target,
            source: &s.source,
        },
        &raw,
        &to_record(&e, cold_review, &indirect_credit, None)?,
    )?;
    Ok(SavedTake {
        take_id,
        eval_id,
        day,
        target_bpm: target,
        cold: s.cold,
        cold_review,
        cold_note,
        evaluation: e,
    })
}

/// Fields of two stored evaluations that a replay must reproduce.
pub fn differences(a: &EvaluationRecord, b: &EvaluationRecord) -> Vec<&'static str> {
    let mut d = Vec::new();
    if a.evaluator_version != b.evaluator_version {
        d.push("evaluator version");
    }
    if a.alignment != b.alignment {
        d.push("alignment");
    }
    if a.findings != b.findings {
        d.push("findings");
    }
    if a.metrics != b.metrics {
        d.push("metrics");
    }
    if a.passages != b.passages {
        d.push("passages");
    }
    if a.rating != b.rating
        || a.rating_reasons != b.rating_reasons
        || a.ungraded_reason != b.ungraded_reason
    {
        d.push("grade");
    }
    d
}

/// A stored take re-evaluated with its original inputs.
pub struct Reproduced {
    pub row: store::TakeRow,
    pub loaded: Loaded,
    pub stored: store::EvaluationRow,
    pub evaluation: Evaluation,
    pub record: EvaluationRecord,
    /// Fields that differ from the latest stored evaluation.
    pub diff: Vec<&'static str>,
}

pub fn reproduce(st: &Store, take_id: i64) -> Result<Reproduced> {
    let (row, raw) = st.take(take_id)?;
    let stored = st
        .evaluations(take_id)?
        .pop()
        .ok_or_else(|| anyhow!("take {take_id} has no evaluation"))?;
    let loaded = load_segment(st, row.segment_id)?;
    if loaded.row.revision != row.segment_revision {
        bail!(
            "take {take_id} was recorded against segment revision {}, not {}",
            row.segment_revision,
            loaded.row.revision
        );
    }
    let th: Thresholds = serde_json::from_str(&stored.record.thresholds)?;
    let evaluation = evaluate_take(&loaded, &raw, row.target_bpm, &th);
    // Whether it was a cold review, and its credit, worked out again from
    // the log as it is now, with the passages this evaluation reached.
    let mut day = st.take_exposures(Some((&row.score_revision, &row.practice_day)))?;
    for t in day.iter_mut().filter(|t| t.take_id == take_id) {
        t.passages = serde_json::to_string(&evaluation.passages)?;
        t.rating = evaluation
            .outcome
            .rating()
            .map(|r| r.to_string().to_lowercase());
    }
    let a = history::assess(st, &loaded.score, &day, take_id)?;
    let record = to_record(
        &evaluation,
        a.cold_review,
        &a.indirect_credit,
        Some(stored.id),
    )?;
    let diff = differences(&stored.record, &record);
    Ok(Reproduced {
        row,
        loaded,
        stored,
        evaluation,
        record,
        diff,
    })
}
