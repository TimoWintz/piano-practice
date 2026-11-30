//! The replay corpus: scores, timestamped takes and annotated expectations.
//!
//! Each `cases/*.json` names a score, a segment, a target tempo and a take
//! file. Controlled cases carry `expect`: the outcome and every finding by
//! kind, bar, beat and pass. Real takes carry the player's own grade and
//! events, given before seeing the report, and may be held out for a final
//! check. Every case is also saved to a fresh event log, reloaded and
//! re-evaluated, which must reproduce the same evaluation.

use crate::pipeline::{self, differences, to_record};
use anyhow::{anyhow, Context, Result};
use eval::{Evaluation, Finding, Outcome, Thresholds};
use midi_io::RawTake;
use score::{load_file, parse_pitch, Segment};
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
    target_bpm: f64,
    take: PathBuf,
    #[serde(default = "controlled")]
    kind: String,
    #[serde(default)]
    held_out: bool,
    #[serde(default)]
    thresholds: Option<PathBuf>,
    #[serde(default)]
    expect: Option<Expect>,
    /// Real takes: the player's grade, given before seeing the report.
    #[serde(default)]
    player_grade: Option<String>,
    /// Real takes: the events the player noticed.
    #[serde(default)]
    player_events: Vec<Annotated>,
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

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Annotated {
    kind: String,
    bar: String,
    beat: f64,
    #[serde(default = "one")]
    pass: u32,
    #[serde(default)]
    hand: Option<String>,
    #[serde(default)]
    written: Option<String>,
    #[serde(default)]
    played: Option<String>,
}

fn one() -> u32 {
    1
}

impl Annotated {
    fn describe(&self) -> String {
        let mut s = format!(
            "{} at bar {} beat {}",
            self.kind,
            self.bar,
            score::fmt_beat(self.beat)
        );
        if self.pass != 1 {
            s += &format!(" pass {}", self.pass);
        }
        s
    }

    fn matches(&self, f: &Finding) -> bool {
        let p = f.position();
        if f.kind() != self.kind
            || p.bar != self.bar
            || (p.beat - self.beat).abs() > 1e-3
            || p.pass != self.pass
        {
            return false;
        }
        let pitch_ok = |want: &Option<String>, got: Option<u8>| match (want, got) {
            (None, _) => true,
            (Some(w), Some(g)) => parse_pitch(w) == Some(g),
            (Some(_), None) => false,
        };
        let (hand, written, played) = match f {
            Finding::WrongNote {
                hand,
                written,
                played,
                ..
            } => (Some(*hand), Some(*written), Some(*played)),
            Finding::MissedNote { hand, written, .. } => (Some(*hand), Some(*written), None),
            Finding::ExtraNote { played, .. } => (None, None, Some(*played)),
            _ => (None, None, None),
        };
        let hand_ok = match (&self.hand, hand) {
            (None, _) => true,
            (Some(w), Some(h)) => {
                w.eq_ignore_ascii_case(&h.to_string()) || w.eq_ignore_ascii_case(h.short())
            }
            (Some(_), None) => false,
        };
        hand_ok && pitch_ok(&self.written, written) && pitch_ok(&self.played, played)
    }
}

fn describe_finding(f: &Finding) -> String {
    let p = f.position();
    let mut s = format!(
        "{} at bar {} beat {}",
        f.kind(),
        p.bar,
        score::fmt_beat(p.beat)
    );
    if p.pass != 1 {
        s += &format!(" pass {}", p.pass);
    }
    s
}

/// Match annotations to findings one to one. Returns (unmatched annotations,
/// unmatched findings).
fn match_events<'a>(
    want: &'a [Annotated],
    got: &'a [Finding],
) -> (Vec<&'a Annotated>, Vec<&'a Finding>) {
    let mut used = vec![false; got.len()];
    let mut missing = Vec::new();
    for a in want {
        match (0..got.len()).find(|&i| !used[i] && a.matches(&got[i])) {
            Some(i) => used[i] = true,
            None => missing.push(a),
        }
    }
    let extra = got
        .iter()
        .zip(&used)
        .filter(|(_, u)| !**u)
        .map(|(f, _)| f)
        .collect();
    (missing, extra)
}

fn outcome_name(o: &Outcome) -> String {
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
    let segment = Segment::resolve(&score, &c.segment)?;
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
                score_revision: &l.score.revision,
                name: &c.segment,
                spec: &c.segment,
                unfolded_start: l.segment.start,
                unfolded_end: l.segment.end,
                target_bpm: c.target_bpm,
            },
            "corpus",
        )?;
        let (id, _) = st.insert_take_with_evaluation(
            &NewTake {
                segment: &seg,
                recorded_at: "corpus",
                practice_day: "corpus",
                mode: "cold",
                guidance: "none",
                target_bpm: c.target_bpm,
                source: "corpus",
            },
            &l.raw,
            &to_record(e, false, None)?,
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
    let diff = differences(&stored.record, &to_record(&again, false, None)?);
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

#[derive(Default)]
struct Agreement {
    takes: usize,
    grade_agree: usize,
    events_annotated: usize,
    events_missed: usize,
    false_alarms: usize,
}

pub fn run(dir: &Path, include_held_out: bool) -> Result<bool> {
    let cases_dir = dir.join("cases");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&cases_dir)
        .with_context(|| format!("reading {}", cases_dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    let (mut passed, mut failed, mut skipped) = (0, 0, 0);
    let mut tuning = Agreement::default();
    let mut held = Agreement::default();
    for f in &files {
        let name = f.file_stem().unwrap().to_string_lossy().to_string();
        let text = std::fs::read_to_string(f)?;
        let c: Case =
            serde_json::from_str(&text).with_context(|| format!("parsing {}", f.display()))?;
        if c.held_out && !include_held_out {
            skipped += 1;
            continue;
        }
        let base = f.parent().unwrap();
        crate::pipeline::valid_tempo(c.target_bpm).with_context(|| format!("case {name}"))?;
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

        match c.kind.as_str() {
            "controlled" => {
                let x = c
                    .expect
                    .as_ref()
                    .ok_or_else(|| anyhow!("controlled case {name} has no `expect`"))?;
                let got = outcome_name(&e.outcome);
                if got != x.outcome.to_lowercase() {
                    problems.push(format!("outcome {got}, expected {}", x.outcome));
                }
                let (missing, extra) = match_events(&x.findings, &e.findings);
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
                        other => {
                            problems.push(format!("playing tempo {other:?}, expected {lo}–{hi}"))
                        }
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
            }
            "real" => {
                let a = if c.held_out { &mut held } else { &mut tuning };
                a.takes += 1;
                if let Some(g) = &c.player_grade {
                    if outcome_name(&e.outcome) == g.to_lowercase() {
                        a.grade_agree += 1;
                    }
                }
                let (missing, extra) = match_events(&c.player_events, &e.findings);
                a.events_annotated += c.player_events.len();
                a.events_missed += missing.len();
                a.false_alarms += extra.len();
            }
            other => problems.push(format!("unknown case kind {other:?}")),
        }

        if problems.is_empty() && c.kind == "real" {
            println!(
                "REAL  {name:<28} {} (graded {})",
                c.description,
                outcome_name(&e.outcome)
            );
        } else if problems.is_empty() {
            passed += 1;
            println!("PASS  {name:<28} {}", c.description);
        } else {
            failed += 1;
            println!("FAIL  {name:<28} {}", c.description);
            for p in problems {
                println!("        {p}");
            }
        }
    }
    println!(
        "\n{passed} passed, {failed} failed{}",
        if skipped > 0 {
            format!(", {skipped} held out (run with --held-out)")
        } else {
            String::new()
        }
    );
    for (label, a) in [
        ("Real takes (tuning)", &tuning),
        ("Real takes (held out)", &held),
    ] {
        if a.takes > 0 {
            println!(
                "{label}: {} takes; grade agreement {}/{}; events {} annotated, {} missed, {} false alarms",
                a.takes, a.grade_agree, a.takes, a.events_annotated, a.events_missed, a.false_alarms
            );
        }
    }
    Ok(failed == 0)
}
