//! The shared pipeline: live capture, file takes and replay all go through
//! [`evaluate_take`], and new takes are saved with [`save_take`].

use crate::history::{self, Assessment, IndirectCredit};
use anyhow::{anyhow, bail, Context, Result};
use eval::{Evaluation, Finding, Metrics, Outcome, Passage, Thresholds};
use midi_io::RawTake;
use score::{load_file, parse_musicxml_as, Score, Segment, PARSER_VERSION};
use serde::Serialize;
use std::path::Path;
use std::sync::{Arc, Mutex};
use store::{EvaluationRecord, Guidance, NewTake, Store, TakeExposure, TakeMode};

pub const DEFAULT_BPM: f64 = 80.0;

pub fn now() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
}

/// Today's practice day on this machine (see [`domain::practice_day`]).
pub fn practice_day() -> String {
    domain::practice_day(chrono::Local::now()).to_string()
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
        1 => stored_score(st, &found[0].0).map(|s| Score::clone(&s)),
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
pub fn stored_score(st: &Store, revision: &str) -> Result<Arc<Score>> {
    stored_score_as(st, revision, PARSER_VERSION)
}

/// How many scores read from a log are kept, most recently used first.
const SCORES_KEPT: usize = 64;

/// Scores read from a log, by revision and score reader version. A
/// revision is the hash of its MusicXML, so a score read once from one log
/// reads the same from any other.
static SCORES: Mutex<Vec<KeptScore>> = Mutex::new(Vec::new());

/// A score kept in [`SCORES`], by revision and score reader version.
type KeptScore = ((String, u32), Arc<Score>);

/// Re-read a score from the log as score reader `parser_version` read it.
/// Each revision is parsed once and then kept (see [`SCORES_KEPT`]).
pub fn stored_score_as(st: &Store, revision: &str, parser_version: u32) -> Result<Arc<Score>> {
    if !st.has_score(revision)? {
        bail!("score revision {revision} is not in the database");
    }
    let kept = |scores: &mut Vec<KeptScore>| {
        let i = scores
            .iter()
            .position(|((r, v), _)| r == revision && *v == parser_version)?;
        let entry = scores.remove(i);
        let score = entry.1.clone();
        scores.insert(0, entry);
        Some(score)
    };
    if let Some(score) = kept(&mut SCORES.lock().unwrap_or_else(|e| e.into_inner())) {
        return Ok(score);
    }
    let xml = st.score_xml(revision)?;
    let score = parse_musicxml_as(&xml, parser_version)?;
    if score.revision != revision {
        bail!("stored score {revision} does not hash to its revision");
    }
    let mut scores = SCORES.lock().unwrap_or_else(|e| e.into_inner());
    // Another thread may have read it meanwhile.
    if let Some(score) = kept(&mut scores) {
        return Ok(score);
    }
    let score = Arc::new(score);
    scores.insert(0, ((revision.to_string(), parser_version), score.clone()));
    scores.truncate(SCORES_KEPT);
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
        Outcome::Graded { rating, reasons } => {
            (Some(rating.as_str().to_string()), reasons.clone(), None)
        }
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
    pub score: Arc<Score>,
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

/// A stored segment with its score, read as when the segment was defined:
/// with the same score reader version, so its bars and its takes' note IDs
/// mean what they meant then.
pub fn load_segment(st: &Store, id: i64) -> Result<Loaded> {
    let row = st.segment(id)?;
    let score = stored_score_as(st, &row.score_revision, row.parser_version)?;
    if row.unfolded_start > row.unfolded_end || row.unfolded_end >= score.unfolded.len() {
        bail!("segment {id} lies outside its score");
    }
    let segment = Segment {
        spec: row.spec.clone(),
        start: row.unfolded_start,
        end: row.unfolded_end,
        hands: row.hands,
    };
    if let Some(bars) = &row.unfolded_bars {
        let now = segment.bars_key(&score);
        if &now != bars {
            bail!(
                "segment {id} was defined on bars {bars} (written measure.pass) of its score, \
                 but the score reader now unfolds that range as {now}"
            );
        }
    }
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

/// Why a take played in wait mode has no grade.
pub const WAIT_UNGRADED: &str = "played in wait mode";

/// [`evaluate_take`] for a take played with `guidance`. A wait-mode take
/// is untimed, so it is not graded; its alignment, metrics and the
/// passages it reached are kept, so it still plays its bars and shows
/// whether it got to the end (`Metrics::reached_end`). Its long waits
/// can throw the timed alignment off, so what it reached is told by
/// playing its keys through the wait-mode follower again: it got to the
/// end only if every onset was played, and its passage runs from the first
/// onset to the last one played (the whole segment once completed; none
/// if stopped before the first was).
pub fn evaluate_guided(
    l: &Loaded,
    raw: &RawTake,
    target_bpm: f64,
    th: &Thresholds,
    guidance: Guidance,
) -> Evaluation {
    let mut e = evaluate_take(l, raw, target_bpm, th);
    if guidance != Guidance::Wait {
        return e;
    }
    if e.outcome.rating().is_some() {
        e.outcome = Outcome::Ungraded {
            reason: WAIT_UNGRADED.into(),
        };
    }
    let mut played = raw.notes_and_pedal().0;
    played.sort_by_key(|n| n.on_us);
    let cue = crate::cue::cue(l, target_bpm, 0);
    let reached = crate::wait::played_through(&cue, played.iter().map(|n| n.pitch));
    e.metrics.reached_end = reached == cue.onsets.len();
    e.passages = onsets_played(l, reached).into_iter().collect();
    e
}

/// The segment's first `onsets` onsets as one passage reached, from its
/// first note to the last of them; `None` for no onset.
fn onsets_played(l: &Loaded, onsets: usize) -> Option<Passage> {
    let mut expected = l.segment.expected_notes(&l.score);
    // The notes of those onsets: expected notes come in onset order, as
    // the cue groups them.
    let mut seen = 0;
    let mut at = None;
    expected.retain(|n| {
        if at != Some(n.onset) {
            at = Some(n.onset);
            seen += 1;
        }
        seen <= onsets
    });
    let (first, last) = (expected.first()?, expected.last()?);
    let mut written: Vec<usize> = expected.iter().map(|n| n.measure).collect();
    written.sort_unstable();
    written.dedup();
    Some(Passage {
        from: first.position.clone(),
        to: last.position.clone(),
        unfolded_from: first.position.unfolded_measure,
        unfolded_to: last.position.unfolded_measure,
        written_measures: written,
    })
}

/// How a new take is to be saved.
#[derive(Clone, Debug, Default)]
pub struct TakeSettings {
    /// Meant as a cold review attempt.
    pub cold: bool,
    /// Target tempo for this take (default: the segment's).
    pub tempo: Option<f64>,
    pub thresholds: Thresholds,
    /// The guidance given during the take, if any.
    pub guidance: Guidance,
    /// Where the take came from: `live` (MIDI), `microphone`, `keyboard` or
    /// a file name.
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
    let e = evaluate_for_saving(l, raw, s)?;
    record_evaluated(st, e, s)
}

/// A take evaluated and not saved yet: [`save_take`] in two steps, so that a
/// program sharing its log between threads need not hold the log while the
/// take is evaluated.
pub struct EvaluatedTake {
    loaded: Loaded,
    raw: RawTake,
    target: f64,
    evaluation: Evaluation,
}

/// The first step of [`save_take`]: evaluate a take of a loaded segment,
/// without the log.
pub fn evaluate_for_saving(l: Loaded, raw: RawTake, s: &TakeSettings) -> Result<EvaluatedTake> {
    let target = valid_tempo(s.tempo.unwrap_or(l.row.target_bpm))?;
    let evaluation = evaluate_guided(&l, &raw, target, &s.thresholds, s.guidance);
    Ok(EvaluatedTake {
        loaded: l,
        raw,
        target,
        evaluation,
    })
}

/// The second step of [`save_take`]: decide whether the evaluated take is a
/// cold review, and append it with its evaluation to the log.
pub fn record_evaluated(st: &mut Store, t: EvaluatedTake, s: &TakeSettings) -> Result<SavedTake> {
    let EvaluatedTake {
        loaded: l,
        raw,
        target,
        evaluation: e,
    } = t;
    let segment_id = l.row.id;
    let day = practice_day();
    let recorded_at = now();
    let mode = if s.cold {
        TakeMode::Cold
    } else {
        TakeMode::Practice
    };
    // The take among the day's others, before it is saved.
    let mut takes = st.take_exposures(Some((&l.row.score_revision, &day)))?;
    takes.push(TakeExposure {
        take_id: i64::MAX,
        segment_id,
        score_revision: l.row.score_revision.clone(),
        practice_day: day.clone(),
        recorded_at: recorded_at.clone(),
        mode,
        guidance: s.guidance,
        hands: l.row.hands,
        passages: serde_json::to_string(&e.passages)?,
        rating: e.outcome.rating().map(|r| r.as_str().to_string()),
        reached_end: e.metrics.reached_end,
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
            guidance: s.guidance,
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
    let evaluation = evaluate_guided(&loaded, &raw, row.target_bpm, &th, row.guidance);
    // Whether it was a cold review, and its credit, worked out again from
    // the log as it is now, with the passages this evaluation reached.
    let mut day = st.take_exposures(Some((&row.score_revision, &row.practice_day)))?;
    for t in day.iter_mut().filter(|t| t.take_id == take_id) {
        t.passages = serde_json::to_string(&evaluation.passages)?;
        t.rating = evaluation.outcome.rating().map(|r| r.as_str().to_string());
        t.reached_end = evaluation.metrics.reached_end;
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

#[cfg(test)]
mod tests {
    use super::*;
    use store::NewSegment;

    const GRACE: &str = r#"<?xml version="1.0"?><score-partwise><part-list><score-part id="P1"/></part-list><part id="P1">
<measure number="1"><attributes><divisions>1</divisions><time><beats>2</beats><beat-type>4</beat-type></time></attributes>
<note><pitch><step>C</step><octave>4</octave></pitch><duration>1</duration></note>
<note><grace/><pitch><step>D</step><octave>4</octave></pitch></note>
<note><pitch><step>E</step><octave>4</octave></pitch><duration>1</duration></note></measure>
<measure number="2"><note><pitch><step>F</step><octave>4</octave></pitch><duration>2</duration></note></measure>
</part></score-partwise>"#;

    #[test]
    fn a_stored_score_is_parsed_once_per_reader_version() {
        let st = Store::open_in_memory().unwrap();
        let score = score::parse_musicxml(GRACE).unwrap();
        st.put_score(&score.revision, &score.title, None, GRACE, "now")
            .unwrap();
        let a = stored_score(&st, &score.revision).unwrap();
        let b = stored_score(&st, &score.revision).unwrap();
        assert!(Arc::ptr_eq(&a, &b));
        let v1 = stored_score_as(&st, &score.revision, 1).unwrap();
        assert!(!Arc::ptr_eq(&a, &v1));
        assert_eq!(v1.parser_version, 1);
        // A log without the score still fails, rather than borrowing from another log.
        let other = Store::open_in_memory().unwrap();
        assert!(stored_score(&other, &score.revision).is_err());
        // Once it holds the revision, it shares the parsed score.
        other
            .put_score(&score.revision, &score.title, None, GRACE, "now")
            .unwrap();
        assert!(Arc::ptr_eq(
            &a,
            &stored_score(&other, &score.revision).unwrap()
        ));
    }

    fn define(st: &Store, score: &Score, version: u32, bars: Option<&str>, bpm: f64) -> i64 {
        let seg = Segment::resolve(score, "1-2").unwrap();
        let (row, _) = st
            .put_segment(
                &NewSegment {
                    item_type: store::ItemType::Segment,
                    parent_id: None,
                    score_revision: &score.revision,
                    name: "x",
                    spec: "1-2",
                    unfolded_start: seg.start,
                    unfolded_end: seg.end,
                    target_bpm: bpm,
                    hands: score::Hands::Both,
                    tempo_percent: 100,
                    parser_version: version,
                    unfolded_bars: bars,
                },
                "now",
            )
            .unwrap();
        row.id
    }

    #[test]
    fn a_segment_is_read_with_the_parser_version_it_was_defined_under() {
        let st = Store::open_in_memory().unwrap();
        let score = score::parse_musicxml(GRACE).unwrap();
        st.put_score(&score.revision, &score.title, None, GRACE, "now")
            .unwrap();
        // A segment from before parser versions: its takes name E4 as n1.
        let old = define(&st, &score, 1, None, 90.0);
        let l = load_segment(&st, old).unwrap();
        assert_eq!(l.score.parser_version, 1);
        let ids: Vec<u32> = l
            .segment
            .expected_notes(&l.score)
            .iter()
            .map(|n| n.occurrence.note.0)
            .collect();
        assert_eq!(ids, [0, 1, 2]);
        // Defining the same bars again keeps the old row and its numbering.
        let key = l.segment.bars_key(&score);
        assert_eq!(define(&st, &score, 2, Some(&key), 90.0), old);
        assert_eq!(load_segment(&st, old).unwrap().score.parser_version, 1);
        // The same bars at another tempo share are a new row, numbered as now.
        let (slow, _) = st
            .put_segment(
                &NewSegment {
                    item_type: store::ItemType::Segment,
                    parent_id: None,
                    score_revision: &score.revision,
                    name: "x",
                    spec: "1-2",
                    unfolded_start: 0,
                    unfolded_end: 1,
                    target_bpm: 60.0,
                    hands: score::Hands::Both,
                    tempo_percent: 60,
                    parser_version: score::PARSER_VERSION,
                    unfolded_bars: Some(&key),
                },
                "now",
            )
            .unwrap();
        let l = load_segment(&st, slow.id).unwrap();
        let ids: Vec<u32> = l
            .segment
            .expected_notes(&l.score)
            .iter()
            .map(|n| n.occurrence.note.0)
            .collect();
        assert_eq!(ids, [0, 2, 3]);
    }

    #[test]
    fn a_segment_whose_bars_moved_is_refused() {
        let st = Store::open_in_memory().unwrap();
        let score = score::parse_musicxml(GRACE).unwrap();
        st.put_score(&score.revision, &score.title, None, GRACE, "now")
            .unwrap();
        // As if the reader had unfolded the score differently when the
        // segment was defined.
        let id = define(&st, &score, score::PARSER_VERSION, Some("1.1 0.1"), 90.0);
        let err = load_segment(&st, id).err().unwrap().to_string();
        assert!(err.contains("now unfolds that range as 0.1 1.1"), "{err}");
        // And the log will not reuse it for other bars.
        let seg = Segment::resolve(&score, "1-2").unwrap();
        let err = st
            .put_segment(
                &NewSegment {
                    item_type: store::ItemType::Segment,
                    parent_id: None,
                    score_revision: &score.revision,
                    name: "x",
                    spec: "1-2",
                    unfolded_start: seg.start,
                    unfolded_end: seg.end,
                    target_bpm: 90.0,
                    hands: score::Hands::Both,
                    tempo_percent: 100,
                    parser_version: score::PARSER_VERSION,
                    unfolded_bars: Some(&seg.bars_key(&score)),
                },
                "now",
            )
            .err()
            .unwrap()
            .to_string();
        assert!(err.contains("covers bars 1.1 0.1"), "{err}");
    }
}
