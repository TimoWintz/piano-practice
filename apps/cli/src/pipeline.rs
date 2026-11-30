//! The shared pipeline behind the commands: live capture, file takes and
//! replay all go through [`evaluate_take`].

use crate::report::{self, ReportContext};
use crate::TakeOpts;
use anyhow::{anyhow, bail, Context, Result};
use eval::{Evaluation, Finding, Metrics, Outcome, Passage, Thresholds};
use midi_io::RawTake;
use score::{load_file, parse_musicxml, Score, Segment};
use std::collections::BTreeSet;
use std::path::Path;
use store::{EvaluationRecord, NewSegment, NewTake, Store};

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

pub fn import(st: &Store, file: &Path) -> Result<()> {
    let (score, xml) = load_file(file)?;
    let name = file.file_name().map(|n| n.to_string_lossy().to_string());
    let new = st.put_score(&score.revision, &score.title, name.as_deref(), &xml, &now())?;
    println!(
        "{} \"{}\"",
        if new { "Imported" } else { "Already imported" },
        score.title
    );
    println!("  revision {}", &score.revision[..12]);
    println!(
        "  {} bars, {} when repeats are unfolded; {} notes",
        score.measures.len(),
        score.unfolded.len(),
        score
            .notes
            .iter()
            .filter(|n| n.pitch.is_some() && n.tied_from.is_none())
            .count()
    );
    match score.tempo_bpm {
        Some(t) => println!("  tempo {t} bpm (quarter notes)"),
        None => println!("  no tempo marking; segments default to {DEFAULT_BPM} bpm"),
    }
    print_unsupported(&score, &score.unsupported);
    Ok(())
}

fn print_unsupported(score: &Score, list: &[score::Unsupported]) {
    if list.is_empty() {
        return;
    }
    println!("  Not handled by the evaluator yet:");
    for u in list {
        match u.measure {
            Some(m) => println!("    bar {}: {}", score.measure_label(m), u.what),
            None => println!("    whole score: {}", u.what),
        }
    }
}

pub fn bars(st: &Store, arg: &str) -> Result<()> {
    let score = resolve_score(st, arg)?;
    println!("\"{}\" revision {}", score.title, &score.revision[..12]);
    println!(
        "{:>8}  {:>5}  {:>4}  {:>5}  {:>3}  {:>3}",
        "unfolded", "bar", "pass", "time", "RH", "LH"
    );
    for u in &score.unfolded {
        let m = &score.measures[u.measure];
        let count = |h| {
            score
                .notes
                .iter()
                .filter(|n| {
                    n.measure == u.measure
                        && n.hand == h
                        && n.pitch.is_some()
                        && n.tied_from.is_none()
                })
                .count()
        };
        println!(
            "{:>8}  {:>5}  {:>4}  {:>5}  {:>3}  {:>3}",
            format!("u{}", u.index + 1),
            m.number,
            u.pass,
            format!("{}/{}", m.time.beats, m.time.beat_type),
            count(score::Hand::Right),
            count(score::Hand::Left)
        );
    }
    print_unsupported(&score, &score.unsupported);
    Ok(())
}

pub fn segment_add(
    st: &Store,
    score_arg: &str,
    bars: &str,
    name: Option<&str>,
    tempo: Option<f64>,
    allow_unsupported: bool,
) -> Result<()> {
    let score = resolve_score(st, score_arg)?;
    let seg = Segment::resolve(&score, bars)?;
    let unsupported = seg.unsupported(&score);
    if !unsupported.is_empty() {
        print_unsupported(&score, &unsupported);
        if !allow_unsupported {
            bail!("the segment contains notation the evaluator does not handle; pass --allow-unsupported to define it anyway");
        }
    }
    let n = seg.expected_notes(&score).len();
    if n == 0 {
        bail!("bars {bars} contain no notes to play");
    }
    let target = valid_tempo(tempo.or(score.tempo_bpm).unwrap_or(DEFAULT_BPM))?;
    let default_name = format!("{} {}", score.title, bars);
    let (row, new) = st.put_segment(
        &NewSegment {
            score_revision: &score.revision,
            name: name.unwrap_or(&default_name),
            spec: bars,
            unfolded_start: seg.start,
            unfolded_end: seg.end,
            target_bpm: target,
        },
        &now(),
    )?;
    if !new {
        // The log is append-only and a segment is identified by its bars, so
        // an existing definition cannot take a new name or tempo.
        let mut conflicts = Vec::new();
        if name.is_some_and(|n| n != row.name) {
            conflicts.push(format!("name \"{}\"", row.name));
        }
        if tempo.is_some_and(|t| t != row.target_bpm) {
            conflicts.push(format!("target {} bpm", row.target_bpm));
        }
        if !conflicts.is_empty() {
            bail!(
                "segment {} already covers these bars, with {}; use it as it is, and pass --tempo to `record` or `grade` to practise at another tempo",
                row.id,
                conflicts.join(" and ")
            );
        }
    }
    println!(
        "{} segment {}: \"{}\" ({}, {n} notes), target {} bpm",
        if new { "Defined" } else { "Already defined:" },
        row.id,
        row.name,
        seg.describe(&score),
        row.target_bpm
    );
    Ok(())
}

pub fn segment_list(st: &Store) -> Result<()> {
    let segs = st.segments()?;
    if segs.is_empty() {
        println!("No segments yet. Define one with `piano segment add <score> <bars>`.");
    }
    for s in segs {
        println!(
            "{:>4}  {:<32}  bars {:<10}  {:>5} bpm  score {}",
            s.id,
            s.name,
            s.spec,
            s.target_bpm,
            &s.score_revision[..12]
        );
    }
    Ok(())
}

pub fn to_record(
    e: &Evaluation,
    cold_review: bool,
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
        indirect_credit: "[]".into(),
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

/// Whether a take is the first contact with its material today.
fn first_contact_today(
    st: &Store,
    score_revision: &str,
    day: &str,
    before_take: i64,
    passages: &[Passage],
) -> Result<bool> {
    let mine: BTreeSet<usize> = passages
        .iter()
        .flat_map(|p| p.written_measures.iter().copied())
        .collect();
    for (_, json) in st.earlier_passages(score_revision, day, before_take)? {
        let earlier: Vec<Passage> = serde_json::from_str(&json)?;
        if earlier
            .iter()
            .flat_map(|p| p.written_measures.iter())
            .any(|m| mine.contains(m))
        {
            return Ok(false);
        }
    }
    Ok(true)
}

pub fn save_and_report(
    st: &mut Store,
    segment_id: i64,
    raw: RawTake,
    source: &str,
    guidance: &str,
    opts: &TakeOpts,
) -> Result<()> {
    let l = load_segment(st, segment_id)?;
    let target = valid_tempo(opts.tempo.unwrap_or(l.row.target_bpm))?;
    let th = load_thresholds(opts.thresholds.as_deref())?;
    let e = evaluate_take(&l, &raw, target, &th);
    let day = practice_day();
    let recorded_at = now();
    // Every take already in the log was recorded before this one.
    let first_contact =
        first_contact_today(st, &l.row.score_revision, &day, i64::MAX, &e.passages)?;
    // A cold review is unguided, graded, and the first contact of the day.
    let cold_review =
        opts.cold && guidance == "none" && e.outcome.rating().is_some() && first_contact;
    let (take_id, eval_id) = st.insert_take_with_evaluation(
        &NewTake {
            segment: &l.row,
            recorded_at: &recorded_at,
            practice_day: &day,
            mode: if opts.cold { "cold" } else { "practice" },
            guidance,
            target_bpm: target,
            source,
        },
        &raw,
        &to_record(&e, cold_review, None)?,
    )?;
    if opts.label {
        crate::validate::ask_label(st, take_id, &e)?;
    }
    if opts.json {
        println!(
            "{}",
            serde_json::to_string_pretty(
                &serde_json::json!({ "take": take_id, "evaluation": eval_id, "cold_review": cold_review, "result": e })
            )?
        );
        return Ok(());
    }
    let ctx = ReportContext {
        title: l.score.title.clone(),
        segment: format!(
            "segment {} \"{}\", {}",
            l.row.id,
            l.row.name,
            l.segment.describe(&l.score)
        ),
        take: Some(format!(
            "Take {take_id} · {day} · {}{}",
            if opts.cold {
                "cold attempt"
            } else {
                "practice"
            },
            match (opts.cold, cold_review, e.outcome.rating().is_some()) {
                (false, _, _) => "",
                (true, true, _) => " (counts as today's cold review)",
                (true, false, false) => " (not a cold review: the take is ungraded)",
                _ if guidance != "none" => " (not a cold review: played with a metronome)",
                (true, false, true) => " (not a cold review: these bars were already played today)",
            }
        )),
    };
    print!("{}", report::render(&ctx, &e));
    Ok(())
}

pub fn check(
    score_path: &Path,
    bars: &str,
    take: &Path,
    tempo: Option<f64>,
    th: Option<&Path>,
    json: bool,
) -> Result<()> {
    let (score, _) = load_file(score_path)?;
    let segment = Segment::resolve(&score, bars)?;
    let raw = RawTake::load(take)?;
    let th = load_thresholds(th)?;
    let target = valid_tempo(tempo.or(score.tempo_bpm).unwrap_or(DEFAULT_BPM))?;
    let e = eval::evaluate(&segment.expected_notes(&score), &raw, target, &th);
    if json {
        println!("{}", serde_json::to_string_pretty(&e)?);
    } else {
        let unsupported = segment.unsupported(&score);
        if !unsupported.is_empty() {
            print_unsupported(&score, &unsupported);
        }
        let ctx = ReportContext {
            title: score.title.clone(),
            segment: segment.describe(&score),
            take: None,
        };
        print!("{}", report::render(&ctx, &e));
    }
    Ok(())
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

/// Re-evaluate a stored take with its original inputs. Returns whether the
/// result matches the latest stored evaluation.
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
    let record = to_record(&evaluation, stored.record.cold_review, Some(stored.id))?;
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

pub fn replay(st: &Store, take_id: i64, append: bool, json: bool) -> Result<bool> {
    let Reproduced {
        row,
        loaded: l,
        stored,
        evaluation: e,
        record: rec,
        diff,
    } = reproduce(st, take_id)?;
    let latest = &stored;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(
                &serde_json::json!({ "take": take_id, "compared_with": latest.id, "identical": diff.is_empty(), "differences": diff, "result": e })
            )?
        );
    } else if diff.is_empty() {
        println!(
            "Replay of take {take_id}: identical to stored evaluation {} (alignment, metrics and grade; evaluator {}).",
            latest.id, e.evaluator_version
        );
    } else {
        println!(
            "Replay of take {take_id} differs from stored evaluation {} (evaluator {} then, {} now) in: {}.",
            latest.id,
            latest.record.evaluator_version,
            e.evaluator_version,
            diff.join(", ")
        );
    }
    if !diff.is_empty() && append {
        let id = st.insert_evaluation(take_id, &rec)?;
        println!("Appended evaluation {id}, which replaces {}.", latest.id);
    }
    if !json {
        let ctx = ReportContext {
            title: l.score.title.clone(),
            segment: format!(
                "segment {} \"{}\", {}",
                l.row.id,
                l.row.name,
                l.segment.describe(&l.score)
            ),
            take: Some(format!(
                "Take {take_id} · {} · {} (replayed)",
                row.practice_day, row.mode
            )),
        };
        print!("{}", report::render(&ctx, &e));
    }
    Ok(diff.is_empty())
}

pub fn show(st: &Store, take_id: i64, json: bool) -> Result<()> {
    let (row, _) = st.take(take_id)?;
    let evals = st.evaluations(take_id)?;
    let latest = evals
        .last()
        .ok_or_else(|| anyhow!("take {take_id} has no evaluation"))?;
    let e = from_record(&latest.record)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&e)?);
        return Ok(());
    }
    let l = load_segment(st, row.segment_id)?;
    let ctx = ReportContext {
        title: l.score.title.clone(),
        segment: format!(
            "segment {} \"{}\", {}",
            l.row.id,
            l.row.name,
            l.segment.describe(&l.score)
        ),
        take: Some(format!(
            "Take {take_id} · {} · {}{} · evaluation {}",
            row.practice_day,
            row.mode,
            if latest.record.cold_review {
                " (cold review)"
            } else {
                ""
            },
            latest.id
        )),
    };
    print!("{}", report::render(&ctx, &e));
    Ok(())
}

pub fn takes(st: &Store, segment: Option<i64>) -> Result<()> {
    let rows = st.takes(segment)?;
    if rows.is_empty() {
        println!("No takes yet.");
    }
    for t in rows {
        let evals = st.evaluations(t.id)?;
        let grade = evals
            .last()
            .map(|e| e.record.rating.clone().unwrap_or_else(|| "ungraded".into()))
            .unwrap_or_else(|| "-".into());
        println!(
            "{:>5}  segment {:>3}  {}  {:<8}  {:>5} bpm  {:<8}  {}",
            t.id, t.segment_id, t.practice_day, t.mode, t.target_bpm, grade, t.source
        );
    }
    Ok(())
}
