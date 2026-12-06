//! The synthetic sweep: every repertoire segment, played many times with
//! random slips whose truth is known, under steady and human timing.
//!
//! The hand-written corpus checks each mechanism once, by name. The sweep
//! checks the same mechanisms across the music actually practised: each
//! take is a segment (both hands or one, at full tempo or slower) rendered
//! with `synth`, with up to three slips (a wrong, missed or extra note, or
//! a hesitation) at random positions. Since the truth is known exactly, it
//! measures rates rather than passing or failing case by case:
//!
//! - the injected slips the evaluator finds, with their kind, bar, beat,
//!   pass, hand and pitches;
//! - findings that were not injected (false alarms), per take;
//! - that every grade follows the milestone 1 rules from the evaluation's
//!   own findings and metrics. Whether those rules give the right grades is
//!   for milestone 4 to judge, by how well they predict later attempts; the
//!   grades the injected slips call for are shown for information.
//!
//! Everything is deterministic: a seed gives the same takes, and every
//! failure comes with the `piano synth` and `piano check` commands that
//! reproduce it.

use crate::synth::{render, Lcg, Plan, Pos};
use anyhow::{bail, Result};
use eval::{Thresholds, EVALUATOR_VERSION};
use practice::labels::{describe_finding, match_events, Annotated};
use practice::repertoire::{self, Piece};
use score::{fmt_beat, pitch_name, ExpectedNote, Hand, Hands, Score, Segment};
use serde::Serialize;
use std::collections::BTreeMap;

/// How a take is played.
#[derive(Clone, Debug, Serialize)]
pub struct Profile {
    pub name: &'static str,
    pub jitter_ms: f64,
    pub drift: f64,
    pub hand_lag_ms: f64,
}

impl Profile {
    fn describe(&self) -> String {
        let mut s = format!("onsets ±{} ms", self.jitter_ms);
        if self.drift > 0.0 {
            s += &format!(", tempo drifting ±{:.0}%", self.drift * 100.0);
        }
        if self.hand_lag_ms != 0.0 {
            s += &format!(", left hand {:+} ms", self.hand_lag_ms);
        }
        s
    }
}

pub const PROFILES: [Profile; 2] = [
    Profile {
        name: "steady",
        jitter_ms: 8.0,
        drift: 0.0,
        hand_lag_ms: 0.0,
    },
    Profile {
        name: "human",
        jitter_ms: 25.0,
        drift: 0.04,
        hand_lag_ms: 15.0,
    },
];

/// What the sweep must reach, for every profile. Every grade must also
/// follow the rules: that has no threshold.
#[derive(Clone, Debug, Serialize)]
pub struct Gate {
    pub recall: f64,
    pub false_alarms_per_take: f64,
}

impl Default for Gate {
    fn default() -> Self {
        Gate {
            recall: 0.98,
            false_alarms_per_take: 0.05,
        }
    }
}

#[derive(clap::Args)]
pub struct SweepArgs {
    /// Takes per segment and profile
    #[arg(long, default_value_t = 4)]
    pub seeds: u64,
    /// Only this profile: steady or human
    #[arg(long)]
    pub profile: Option<String>,
    /// Only this piece (its repertoire id)
    #[arg(long)]
    pub piece: Option<String>,
    /// How many failing takes to show
    #[arg(long, default_value_t = 8)]
    pub show: usize,
    /// Candidate grading thresholds as JSON (default: built in)
    #[arg(long)]
    pub thresholds: Option<std::path::PathBuf>,
    #[arg(long)]
    pub json: bool,
}

/// One injected slip: the annotation it must match, and how to render it.
struct Slip {
    truth: Annotated,
    render: Inject,
}

enum Inject {
    Wrong(Pos, u8),
    Miss(Pos),
    Extra(Pos, f64, u8),
    Pause(Pos, f64),
}

/// Notes sharing an onset.
struct Group {
    q: f64,
    notes: Vec<usize>,
}

fn groups(expected: &[ExpectedNote]) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    for (i, e) in expected.iter().enumerate() {
        let q = score::q_to_f64(e.onset);
        match out.last_mut() {
            Some(g) if (g.q - q).abs() < 1e-9 => g.notes.push(i),
            _ => out.push(Group { q, notes: vec![i] }),
        }
    }
    out
}

/// The take a seed gives: hands, tempo share and slips.
pub struct Take {
    pub piece: String,
    pub bars: String,
    pub hands: Hands,
    pub percent: u32,
    pub target_bpm: f64,
    plan: Plan,
    slips: Vec<Slip>,
}

impl Take {
    /// The commands that reproduce it.
    pub fn commands(&self) -> [String; 2] {
        let score = format!("repertoire/scores/{}.musicxml", self.piece);
        let hands = if self.hands == Hands::Both {
            String::new()
        } else {
            format!(" --hands {}", self.hands)
        };
        let p = &self.plan;
        let mut synth = format!(
            "piano synth {score} {} --tempo {}{hands} --jitter-ms {} --seed {}",
            self.bars, self.target_bpm, p.jitter_ms, p.seed
        );
        if p.drift > 0.0 {
            synth += &format!(" --drift {}", p.drift);
        }
        if p.hand_lag_ms != 0.0 {
            synth += &format!(" --hand-lag-ms {}", p.hand_lag_ms);
        }
        for s in &self.slips {
            synth += &match &s.render {
                Inject::Wrong(pos, x) => format!(" --wrong {}={}", fmt_pos(pos), pitch_name(*x)),
                Inject::Miss(pos) => format!(" --miss {}", fmt_pos(pos)),
                Inject::Extra(pos, ms, x) => {
                    format!(" --extra {}+{ms:.0}={}", fmt_pos(pos), pitch_name(*x))
                }
                Inject::Pause(pos, ms) => format!(" --pause {}={ms:.0}", fmt_pos(pos)),
            };
        }
        synth += " -o take.json";
        let check = format!(
            "piano check {score} {} take.json --tempo {}{hands}",
            self.bars, self.target_bpm
        );
        [synth, check]
    }

    fn describe(&self) -> String {
        format!(
            "{} bars {}{}{}",
            self.piece,
            self.bars,
            if self.hands == Hands::Both {
                String::new()
            } else {
                format!(", {} hand", self.hands)
            },
            if self.percent == 100 {
                String::new()
            } else {
                format!(", {}%", self.percent)
            }
        )
    }
}

fn fmt_pos(p: &Pos) -> String {
    let mut s = format!("{}:{}", p.bar, fmt_beat(p.beat));
    if p.pass != 1 {
        s += &format!("@{}", p.pass);
    }
    if let Some(h) = p.hand {
        s += if h == Hand::Right { "/R" } else { "/L" };
    }
    s
}

fn at(e: &ExpectedNote) -> Annotated {
    Annotated {
        kind: String::new(),
        bar: e.position.bar.clone(),
        beat: Some(e.position.beat),
        pass: Some(e.position.pass),
        hand: None,
        written: None,
        played: None,
    }
}

/// Plan one take of a segment: the hands and tempo share, then up to three
/// slips at least four onsets apart, away from the segment's first onset
/// and its last three (the hand-written corpus covers the edges).
#[allow(clippy::too_many_arguments)]
fn plan_take(
    piece: &Piece,
    score: &Score,
    bars: &str,
    profile: &Profile,
    seed: u64,
    rng: &mut Lcg,
) -> Result<Option<(Take, Vec<ExpectedNote>)>> {
    let hands = match rng.below(5) {
        0 => Hands::Right,
        1 => Hands::Left,
        _ => Hands::Both,
    };
    let percent = [100, 100, 80, 60][rng.below(4)];
    let segment = Segment {
        hands,
        ..Segment::resolve(score, bars)?
    };
    let expected = segment.expected_notes(score);
    if expected.is_empty() {
        return Ok(None);
    }
    let target_bpm = (piece.tempo * percent as f64 / 100.0 * 100.0).round() / 100.0;
    let q_ms = 60000.0 / target_bpm;
    let gs = groups(&expected);
    let mut plan = Plan::clean(target_bpm, seed);
    plan.jitter_ms = profile.jitter_ms;
    plan.drift = profile.drift;
    plan.hand_lag_ms = profile.hand_lag_ms;

    // Pitches written near group g: a slip must not be mistaken for them.
    let near = |g: usize| -> Vec<u8> {
        let q = gs[g].q;
        expected
            .iter()
            .filter(|e| {
                let eq = score::q_to_f64(e.onset);
                eq > q - 4.0 && eq < q + 1.5
            })
            .map(|e| e.pitch)
            .collect()
    };
    let free = |p: i32, taken: &[u8]| -> Option<u8> {
        (21..=108)
            .contains(&p)
            .then_some(p as u8)
            .filter(|p| !taken.contains(p))
    };

    let mut slips: Vec<Slip> = Vec::new();
    let want = rng.below(4);
    let mut used: Vec<usize> = Vec::new();
    let candidates: Vec<usize> = if gs.len() >= 8 {
        (1..gs.len() - 3).collect()
    } else {
        vec![]
    };
    let mut tries = 0;
    while slips.len() < want && tries < 40 && !candidates.is_empty() {
        tries += 1;
        let g = candidates[rng.below(candidates.len())];
        if used.iter().any(|&u| u.abs_diff(g) < 4) {
            continue;
        }
        let group = &gs[g];
        // The top note of one hand at this onset.
        let hand = expected[group.notes[rng.below(group.notes.len())]].hand;
        let top = *group
            .notes
            .iter()
            .filter(|&&i| expected[i].hand == hand)
            .max_by_key(|&&i| expected[i].pitch)
            .unwrap();
        let e = &expected[top];
        let pos = Pos::of(e);
        let taken = near(g);
        let slip = match rng.below(4) {
            0 => {
                let steps = [1, -1, 2, -2];
                let start = rng.below(4);
                let Some(x) = (0..4)
                    .map(|k| steps[(start + k) % 4])
                    .find_map(|d| free(e.pitch as i32 + d, &taken))
                else {
                    continue;
                };
                Slip {
                    truth: Annotated {
                        kind: "wrong_note".into(),
                        hand: Some(hand.to_string()),
                        written: Some(pitch_name(e.pitch)),
                        played: Some(pitch_name(x)),
                        ..at(e)
                    },
                    render: Inject::Wrong(pos, x),
                }
            }
            1 => Slip {
                truth: Annotated {
                    kind: "missed_note".into(),
                    hand: Some(hand.to_string()),
                    written: Some(pitch_name(e.pitch)),
                    ..at(e)
                },
                render: Inject::Miss(pos),
            },
            2 => {
                let d = (3 + rng.below(5) as i32) * if rng.below(2) == 0 { 1 } else { -1 };
                let Some(x) = free(e.pitch as i32 + d, &taken) else {
                    continue;
                };
                // Between this onset and the next, nearer this one.
                let gap_ms = (gs[g + 1].q - group.q) * q_ms;
                Slip {
                    // Placed at the nearest written onset, which timing can
                    // shift: the bar and the pitch identify it.
                    truth: Annotated {
                        kind: "extra_note".into(),
                        beat: None,
                        played: Some(pitch_name(x)),
                        ..at(e)
                    },
                    render: Inject::Extra(Pos { hand: None, ..pos }, 0.4 * gap_ms, x),
                }
            }
            _ => {
                // Clearly a hesitation by every threshold, and clearly not a
                // stop: at least 1.8 times the written interval, 0.8 quarters
                // and 400 ms longer than written.
                let interval = (group.q - gs[g - 1].q) * q_ms;
                let ms = (0.8 * interval).max(0.8 * q_ms).max(400.0);
                if ms >= 3.0 * q_ms && ms >= 2000.0 {
                    continue;
                }
                Slip {
                    truth: Annotated {
                        kind: "hesitation".into(),
                        ..at(e)
                    },
                    render: Inject::Pause(Pos { hand: None, ..pos }, ms.round()),
                }
            }
        };
        used.push(g);
        slips.push(slip);
    }
    for s in &slips {
        match &s.render {
            Inject::Wrong(p, x) => plan.wrong.push((p.clone(), *x)),
            Inject::Miss(p) => plan.miss.push(p.clone()),
            Inject::Extra(p, ms, x) => plan.extra.push((p.clone(), ms.round(), *x)),
            Inject::Pause(p, ms) => plan.pause.push((p.clone(), *ms)),
        }
    }
    // Rounded as the command line will show them.
    for s in slips.iter_mut() {
        if let Inject::Extra(_, ms, _) = &mut s.render {
            *ms = ms.round();
        }
    }
    Ok(Some((
        Take {
            piece: piece.id.clone(),
            bars: bars.to_string(),
            hands,
            percent,
            target_bpm,
            plan,
            slips,
        },
        expected,
    )))
}

/// The grade the injected slips call for, at the target tempo.
fn expected_grade(slips: &[Slip], notes: usize, th: &Thresholds) -> &'static str {
    let pitch = slips
        .iter()
        .filter(|s| s.truth.kind != "hesitation")
        .count() as u32;
    let hes = slips.len() as u32 - pitch;
    let allowed = th
        .pass_max_pitch_errors
        .max((th.pass_max_pitch_error_rate * notes as f64).floor() as u32);
    if pitch > allowed || hes > th.pass_max_hesitations {
        "again"
    } else if pitch == 0 && hes == 0 {
        "good"
    } else {
        "hard"
    }
}

#[derive(Default, Serialize)]
pub struct Stats {
    pub profile: String,
    pub takes: usize,
    pub clean_takes: usize,
    pub injected: usize,
    pub found: usize,
    /// kind -> (injected, found)
    pub by_kind: BTreeMap<String, (usize, usize)>,
    pub false_alarms: usize,
    /// kind -> count
    pub false_alarm_kinds: BTreeMap<String, usize>,
    pub clean_takes_with_false_alarms: usize,
    /// Grades that do not follow the rules from the evaluation's findings
    /// and metrics.
    pub rules_broken: usize,
    /// Grades the injected slips call for (for information).
    pub grade_agree: usize,
    /// "expected→got" -> count, disagreements only
    pub confusion: BTreeMap<String, usize>,
    #[serde(skip)]
    pub failures: Vec<(String, Vec<String>, [String; 2])>,
}

impl Stats {
    pub fn recall(&self) -> f64 {
        if self.injected == 0 {
            1.0
        } else {
            self.found as f64 / self.injected as f64
        }
    }
    pub fn false_alarm_rate(&self) -> f64 {
        self.false_alarms as f64 / self.takes.max(1) as f64
    }
    pub fn grade_rate(&self) -> f64 {
        self.grade_agree as f64 / self.takes.max(1) as f64
    }
    /// Whether the gate is met. A sweep that graded no take meets nothing.
    pub fn meets(&self, g: &Gate) -> bool {
        self.takes > 0
            && self.recall() >= g.recall
            && self.false_alarm_rate() <= g.false_alarms_per_take
            && self.rules_broken == 0
    }
}

/// Run the sweep for one profile, grading with `th`.
pub fn sweep(profile: &Profile, seeds: u64, only: Option<&str>, th: &Thresholds) -> Result<Stats> {
    let mut st = Stats {
        profile: profile.name.to_string(),
        ..Stats::default()
    };
    let pieces: Vec<Piece> = repertoire::library()?
        .into_iter()
        .filter(|p| only.is_none_or(|id| p.id == id))
        .collect();
    if pieces.is_empty() {
        bail!("no repertoire piece {:?}", only.unwrap_or(""));
    }
    let salt = PROFILES
        .iter()
        .position(|p| p.name == profile.name)
        .unwrap_or(0) as u64;
    for (pi, piece) in pieces.iter().enumerate() {
        let (score, _) = repertoire::score_of(piece)?;
        for (si, def) in piece.segments.iter().enumerate() {
            for k in 0..seeds {
                // The take's seed renders its timing; the planner draws
                // from its own generator, seeded from the same number.
                let seed = 1 + k + seeds * (si as u64 + 1000 * (pi as u64 + 1000 * salt));
                let mut rng = Lcg(seed.wrapping_mul(0x2545_f491_4f6c_dd1d));
                let Some((take, expected)) =
                    plan_take(piece, &score, &def.bars, profile, seed, &mut rng)?
                else {
                    continue;
                };
                let raw = render(&expected, &take.plan)?;
                let e = eval::evaluate(&expected, &raw, take.target_bpm, th);
                record(&mut st, &take, &raw, &e, expected.len(), th);
            }
        }
    }
    Ok(st)
}

fn record(
    st: &mut Stats,
    take: &Take,
    raw: &midi_io::RawTake,
    e: &eval::Evaluation,
    notes: usize,
    th: &Thresholds,
) {
    st.takes += 1;
    if take.slips.is_empty() {
        st.clean_takes += 1;
    }
    let truth: Vec<Annotated> = take.slips.iter().map(|s| s.truth.clone()).collect();
    let (missing, extra) = match_events(&truth, &e.findings, 1e-3);
    st.injected += truth.len();
    st.found += truth.len() - missing.len();
    for t in &truth {
        let k = st.by_kind.entry(t.kind.clone()).or_default();
        k.0 += 1;
        if !missing.iter().any(|m| std::ptr::eq(*m, t)) {
            k.1 += 1;
        }
    }
    st.false_alarms += extra.len();
    for f in &extra {
        *st.false_alarm_kinds
            .entry(f.kind().to_string())
            .or_default() += 1;
    }
    if take.slips.is_empty() && !extra.is_empty() {
        st.clean_takes_with_false_alarms += 1;
    }
    let want = expected_grade(&take.slips, notes, th);
    let got = crate::corpus::outcome_name(&e.outcome);
    if got == want {
        st.grade_agree += 1;
    } else {
        *st.confusion.entry(format!("{want}→{got}")).or_default() += 1;
    }
    let broken = crate::grade_rules::check(e, raw, th);
    if broken.is_some() {
        st.rules_broken += 1;
    }
    let mut problems = Vec::new();
    if let Some(why) = broken {
        problems.push(format!("grade rules broken: {why}"));
    }
    for m in &missing {
        problems.push(format!("not found: {}", describe(m)));
    }
    for f in &extra {
        problems.push(format!("false alarm: {}", describe_finding(f)));
    }
    // A grade that differs only because of the slips found is not a
    // failure of its own: those are counted above.
    if !problems.is_empty() {
        if got != want {
            problems.push(format!("graded {got}; the injected slips call for {want}"));
        }
        st.failures
            .push((take.describe(), problems, take.commands()));
    }
}

fn describe(a: &Annotated) -> String {
    let mut s = a.describe();
    if let Some(h) = &a.hand {
        s += &format!(" {h} hand");
    }
    match (&a.written, &a.played) {
        (Some(w), Some(p)) => s += &format!(" ({w} played as {p})"),
        (Some(w), None) => s += &format!(" ({w})"),
        (None, Some(p)) => s += &format!(" ({p})"),
        _ => {}
    }
    s
}

fn mark(ok: bool) -> &'static str {
    if ok {
        "ok"
    } else {
        "NOT MET"
    }
}

fn pct(x: f64) -> String {
    format!("{:.1}%", x * 100.0)
}

/// The summary lines of one profile, as `piano validate` prints them too.
pub fn print_stats(s: &Stats, p: &Profile, g: &Gate, indent: &str) {
    println!(
        "{indent}{:<7} {} takes ({} clean); {}",
        s.profile,
        s.takes,
        s.clean_takes,
        p.describe()
    );
    println!(
        "{indent}  slips found       {} of {} ({}, need {})  {}",
        s.found,
        s.injected,
        pct(s.recall()),
        pct(g.recall),
        mark(s.recall() >= g.recall)
    );
    let kinds: Vec<String> = s
        .by_kind
        .iter()
        .map(|(k, (n, f))| format!("{} {f}/{n}", k.replace('_', " ")))
        .collect();
    println!("{indent}                    {}", kinds.join(", "));
    println!(
        "{indent}  false alarms      {:.3} per take (at most {}){}  {}",
        s.false_alarm_rate(),
        g.false_alarms_per_take,
        if s.false_alarms == 0 {
            String::new()
        } else {
            let kinds: Vec<String> = s
                .false_alarm_kinds
                .iter()
                .map(|(k, n)| format!("{} ×{n}", k.replace('_', " ")))
                .collect();
            format!(
                "; {}; on {} of {} clean takes",
                kinds.join(", "),
                s.clean_takes_with_false_alarms,
                s.clean_takes
            )
        },
        mark(s.false_alarm_rate() <= g.false_alarms_per_take)
    );
    println!(
        "{indent}  grade rules       {} of {} grades follow them  {}",
        s.takes - s.rules_broken,
        s.takes,
        mark(s.rules_broken == 0)
    );
    let c: Vec<String> = s
        .confusion
        .iter()
        .map(|(k, v)| format!("{k} ×{v}"))
        .collect();
    println!(
        "{indent}  (for information) {} of {} grades as the injected slips call for ({}){}",
        s.grade_agree,
        s.takes,
        pct(s.grade_rate()),
        if c.is_empty() {
            String::new()
        } else {
            format!("; expected→got: {}", c.join(", "))
        }
    );
}

pub fn profiles(only: Option<&str>) -> Result<Vec<&'static Profile>> {
    let ps: Vec<&Profile> = PROFILES
        .iter()
        .filter(|p| only.is_none_or(|n| p.name == n))
        .collect();
    if ps.is_empty() {
        bail!(
            "unknown profile {:?}: use {}",
            only.unwrap_or(""),
            PROFILES.map(|p| p.name).join(" or ")
        );
    }
    Ok(ps)
}

/// Returns whether every profile meets the gate.
pub fn run(a: &SweepArgs) -> Result<bool> {
    let gate = Gate::default();
    let th = practice::pipeline::load_thresholds(a.thresholds.as_deref())?;
    let mut all = Vec::new();
    for p in profiles(a.profile.as_deref())? {
        all.push((p, sweep(p, a.seeds, a.piece.as_deref(), &th)?));
    }
    let ok = all.iter().all(|(_, s)| s.meets(&gate));
    if a.json {
        let stats: Vec<&Stats> = all.iter().map(|(_, s)| s).collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "evaluator_version": EVALUATOR_VERSION,
                "seeds": a.seeds,
                "gate": gate,
                "profiles": PROFILES,
                "stats": stats,
                "passed": ok,
            }))?
        );
        return Ok(ok);
    }
    println!(
        "Synthetic sweep (evaluator {EVALUATOR_VERSION}): every repertoire segment, {} take{} each per profile\n",
        a.seeds,
        if a.seeds == 1 { "" } else { "s" }
    );
    for (p, s) in &all {
        print_stats(s, p, &gate, "");
        println!();
    }
    for (p, s) in &all {
        if s.failures.is_empty() || a.show == 0 {
            continue;
        }
        println!(
            "Failing {} takes ({} of {}; first {}):",
            p.name,
            s.failures.len(),
            s.takes,
            a.show.min(s.failures.len())
        );
        for (what, problems, cmds) in s.failures.iter().take(a.show) {
            println!("  {what}");
            for pr in problems {
                println!("      {pr}");
            }
            for c in cmds {
                println!("      $ {c}");
            }
        }
        println!();
    }
    println!(
        "Verdict: {}",
        if ok {
            "the sweep passes."
        } else if all.iter().all(|(_, s)| s.takes == 0) {
            "not met: no take was graded."
        } else {
            "not met; see the failing takes above."
        }
    );
    Ok(ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_gives_the_same_takes() {
        let piece = &repertoire::library().unwrap()[0];
        let (score, _) = repertoire::score_of(piece).unwrap();
        let bars = &piece.segments[0].bars;
        let one = |seed| {
            let mut rng = Lcg(seed);
            let (t, _) = plan_take(piece, &score, bars, &PROFILES[1], seed, &mut rng)
                .unwrap()
                .unwrap();
            t.commands()
        };
        assert_eq!(one(7), one(7));
        assert!((1..40).any(|s| one(s) != one(7)));
    }

    #[test]
    fn slips_are_apart_and_away_from_the_edges() {
        let lib = repertoire::library().unwrap();
        let mut seen = BTreeMap::<&str, usize>::new();
        for piece in lib.iter().take(5) {
            let (score, _) = repertoire::score_of(piece).unwrap();
            for def in &piece.segments {
                for seed in 0..10 {
                    let mut rng = Lcg(seed + 1);
                    let Some((t, expected)) =
                        plan_take(piece, &score, &def.bars, &PROFILES[0], seed, &mut rng).unwrap()
                    else {
                        continue;
                    };
                    assert!(t.slips.len() <= 3);
                    let gs = groups(&expected);
                    let idx: Vec<usize> = t
                        .slips
                        .iter()
                        .map(|s| {
                            let a = &s.truth;
                            gs.iter()
                                .position(|g| {
                                    let e = &expected[g.notes[0]];
                                    e.position.bar == a.bar
                                        && Some(e.position.pass) == a.pass
                                        && a.beat.is_none_or(|b| (e.position.beat - b).abs() < 1e-9)
                                })
                                .unwrap()
                        })
                        .collect();
                    for (i, &a) in idx.iter().enumerate() {
                        assert!(a >= 1 && a + 3 < gs.len());
                        for &b in &idx[i + 1..] {
                            assert!(
                                a.abs_diff(b) >= 4
                                    || t.slips.iter().any(|s| s.truth.beat.is_none())
                            );
                        }
                    }
                    for s in &t.slips {
                        *seen
                            .entry(match s.render {
                                Inject::Wrong(..) => "wrong",
                                Inject::Miss(..) => "miss",
                                Inject::Extra(..) => "extra",
                                Inject::Pause(..) => "pause",
                            })
                            .or_default() += 1;
                    }
                }
            }
        }
        assert_eq!(seen.len(), 4, "every kind of slip is drawn: {seen:?}");
    }

    #[test]
    fn grades_follow_the_passing_standard() {
        let th = Thresholds::default();
        let slip = |kind: &str| Slip {
            truth: Annotated {
                kind: kind.into(),
                bar: "1".into(),
                beat: None,
                pass: None,
                hand: None,
                written: None,
                played: None,
            },
            render: Inject::Miss(Pos {
                bar: "1".into(),
                beat: 1.0,
                pass: 1,
                hand: None,
            }),
        };
        assert_eq!(expected_grade(&[], 40, &th), "good");
        assert_eq!(expected_grade(&[slip("wrong_note")], 40, &th), "hard");
        assert_eq!(expected_grade(&[slip("hesitation")], 40, &th), "hard");
        assert_eq!(
            expected_grade(&[slip("hesitation"), slip("hesitation")], 40, &th),
            "again"
        );
        let three = [slip("wrong_note"), slip("missed_note"), slip("extra_note")];
        assert_eq!(expected_grade(&three, 40, &th), "again");
        // 5% of 80 notes allows four.
        assert_eq!(expected_grade(&three, 80, &th), "hard");
    }
}
