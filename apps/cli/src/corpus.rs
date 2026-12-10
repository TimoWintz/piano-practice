//! The controlled replay corpus: scores, timestamped takes and annotated
//! expectations.
//!
//! Each `cases/*.json` names a score, a segment, a target tempo and a take
//! file, and carries `expect`: the outcome and every finding by kind, bar,
//! beat and pass. Every case is also saved to a fresh event log, reloaded
//! and re-evaluated, which must reproduce the same evaluation.
//!
//! Real takes and the player's own judgements live in the event log
//! instead; `piano validate` checks those.

use crate::pipeline::{self, differences, to_record};
use anyhow::{anyhow, bail, Context, Result};
use eval::{Evaluation, Outcome, Thresholds};
use midi_io::RawTake;
use practice::labels::{describe_finding, match_events, Annotated};
use score::{load_file, Segment};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use store::{NewSegment, NewTake, Store};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    #[serde(default)]
    description: String,
    score: PathBuf,
    segment: String,
    /// The hands the segment asks for (default both).
    #[serde(default)]
    hands: score::Hands,
    target_bpm: f64,
    take: PathBuf,
    #[serde(default = "controlled")]
    kind: String,
    #[serde(default)]
    thresholds: Option<PathBuf>,
    expect: Expect,
}

fn controlled() -> String {
    "controlled".into()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Expect {
    /// again / hard / good / easy / ungraded
    outcome: String,
    #[serde(default)]
    findings: Vec<Annotated>,
    /// When true (the default), any finding not annotated is a false alarm.
    #[serde(default = "yes")]
    exhaustive: bool,
    #[serde(default)]
    playing_bpm: Option<(f64, f64)>,
    /// The last bar reached, e.g. "3" or "2.2" (bar.pass).
    #[serde(default)]
    reached_to: Option<String>,
}

fn yes() -> bool {
    true
}

/// Controlled annotations give exact beats.
const BEAT_TOLERANCE: f64 = 1e-3;

pub fn outcome_name(o: &Outcome) -> String {
    match o {
        Outcome::Graded { rating, .. } => rating.to_string().to_lowercase(),
        Outcome::Ungraded { .. } => "ungraded".into(),
    }
}

struct Loaded {
    score: score::Score,
    xml: String,
    segment: Segment,
    raw: RawTake,
    th: Thresholds,
}

fn load_case(dir: &Path, c: &Case) -> Result<Loaded> {
    let (score, xml) = load_file(&dir.join(&c.score))?;
    let segment = Segment {
        hands: c.hands,
        ..Segment::resolve(&score, &c.segment)?
    };
    let raw = RawTake::load(&dir.join(&c.take))?;
    let th = pipeline::load_thresholds(c.thresholds.as_ref().map(|p| dir.join(p)).as_deref())?;
    Ok(Loaded {
        score,
        xml,
        segment,
        raw,
        th,
    })
}

/// Save the take to a fresh event log, reopen it, reload everything from the
/// log and re-evaluate. Returns the fields that differ.
fn round_trip(l: &Loaded, c: &Case, e: &Evaluation) -> Result<Vec<&'static str>> {
    let dir = std::env::temp_dir().join(format!(
        "piano-corpus-{}-{}",
        std::process::id(),
        rand_suffix()
    ));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("log.sqlite3");
    let take_id = {
        let mut st = Store::open(&path)?;
        st.put_score(&l.score.revision, &l.score.title, None, &l.xml, "corpus")?;
        let (seg, _) = st.put_segment(
            &NewSegment {
                item_type: store::ItemType::Segment,
                parent_id: None,
                score_revision: &l.score.revision,
                name: &c.segment,
                spec: &c.segment,
                unfolded_start: l.segment.start,
                unfolded_end: l.segment.end,
                target_bpm: c.target_bpm,
                hands: l.segment.hands,
                tempo_percent: 100,
                parser_version: l.score.parser_version,
                unfolded_bars: Some(&l.segment.bars_key(&l.score)),
            },
            "corpus",
        )?;
        let (id, _) = st.insert_take_with_evaluation(
            &NewTake {
                segment: &seg,
                recorded_at: "corpus",
                practice_day: "corpus",
                mode: "cold",
                guidance: store::Guidance::None,
                target_bpm: c.target_bpm,
                source: "corpus",
            },
            &l.raw,
            &to_record(e, false, &[], None)?,
        )?;
        id
    };
    let st = Store::open(&path)?;
    let (row, raw) = st.take(take_id)?;
    let stored = st
        .evaluations(take_id)?
        .pop()
        .ok_or_else(|| anyhow!("evaluation missing"))?;
    let seg = pipeline::load_segment(&st, row.segment_id)?;
    let th: Thresholds = serde_json::from_str(&stored.record.thresholds)?;
    let again = pipeline::evaluate_take(&seg, &raw, row.target_bpm, &th);
    let diff = differences(&stored.record, &to_record(&again, false, &[], None)?);
    drop(st);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(diff)
}

fn rand_suffix() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

pub struct Summary {
    pub passed: usize,
    /// Failed case names, each with its problems.
    pub failed: Vec<(String, Vec<String>)>,
}

/// Run every case in `dir/cases`. Prints a line per case unless `quiet`.
pub fn run(dir: &Path, quiet: bool) -> Result<Summary> {
    let cases_dir = dir.join("cases");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&cases_dir)
        .with_context(|| format!("reading {}", cases_dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    let mut summary = Summary {
        passed: 0,
        failed: vec![],
    };
    for f in &files {
        let name = f.file_stem().unwrap().to_string_lossy().to_string();
        let text = std::fs::read_to_string(f)?;
        let c: Case =
            serde_json::from_str(&text).with_context(|| format!("parsing {}", f.display()))?;
        if c.kind != "controlled" {
            bail!(
                "case {name}: only controlled cases live in the corpus; real takes are checked by `piano validate`"
            );
        }
        let base = f.parent().unwrap();
        pipeline::valid_tempo(c.target_bpm).with_context(|| format!("case {name}"))?;
        let l = load_case(base, &c).with_context(|| format!("loading case {name}"))?;
        let e = eval::evaluate(
            &l.segment.expected_notes(&l.score),
            &l.raw,
            c.target_bpm,
            &l.th,
        );
        let mut problems: Vec<String> = Vec::new();

        let diff = round_trip(&l, &c, &e)
            .with_context(|| format!("replaying case {name} through the event log"))?;
        if !diff.is_empty() {
            problems.push(format!(
                "replay from the event log differs in {}",
                diff.join(", ")
            ));
        }

        if let Some(why) = crate::grade_rules::check(&e, &l.raw, &l.th) {
            problems.push(format!("grade rules broken: {why}"));
        }
        let x = &c.expect;
        let got = outcome_name(&e.outcome);
        if got != x.outcome.to_lowercase() {
            problems.push(format!("outcome {got}, expected {}", x.outcome));
        }
        let (missing, extra) = match_events(&x.findings, &e.findings, BEAT_TOLERANCE);
        for a in missing {
            problems.push(format!("not detected: {}", a.describe()));
        }
        if x.exhaustive {
            for f in extra {
                problems.push(format!("false alarm: {}", describe_finding(f)));
            }
        }
        if let Some((lo, hi)) = x.playing_bpm {
            match e.metrics.playing_bpm {
                Some(b) if b >= lo && b <= hi => {}
                other => problems.push(format!("playing tempo {other:?}, expected {lo}–{hi}")),
            }
        }
        if let Some(to) = &x.reached_to {
            let got = e.passages.first().map(|p| {
                if p.to.repeated {
                    format!("{}.{}", p.to.bar, p.to.pass)
                } else {
                    p.to.bar.clone()
                }
            });
            if got.as_deref() != Some(to.as_str()) {
                problems.push(format!("reached {got:?}, expected bar {to}"));
            }
        }

        if problems.is_empty() {
            summary.passed += 1;
            if !quiet {
                println!("PASS  {name:<28} {}", c.description);
            }
        } else {
            if !quiet {
                println!("FAIL  {name:<28} {}", c.description);
                for p in &problems {
                    println!("        {p}");
                }
            }
            summary.failed.push((name, problems));
        }
    }
    if !quiet {
        println!(
            "\n{} passed, {} failed",
            summary.passed,
            summary.failed.len()
        );
    }
    Ok(summary)
}
