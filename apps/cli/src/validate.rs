//! Milestone 1 validation with as little work as possible.
//!
//! - In the desktop app, a take's report counts as agreeing with the
//!   evaluator unless the player corrects it: another grade, a finding that
//!   was not a mistake, or a slip the evaluator missed. Each change is kept
//!   in the event log as a review. Every fourth reviewed take is held out
//!   automatically.
//! - `--label` on `record` and `grade` still asks for the player's grade and
//!   slips before the report, blind; those labels count too.
//! - `piano validate` runs every check at once: the controlled corpus, the
//!   synthetic sweep, the replay of every stored take, the grade rules on
//!   every stored take, and agreement with the player on the tuning takes.
//!   Grades are checked only for following the rules: whether the rules
//!   give the right grades is for milestone 4, by how well they predict
//!   later attempts. Agreement with the player's grades is shown for
//!   information. `piano validate --final` opens the held-out takes once
//!   and gives the verdict for moving on to scheduling.

use crate::corpus::{self, outcome_name};
use crate::input;
use crate::pipeline::{self, load_segment, now};
use crate::{grade_rules, sweep};
use anyhow::{bail, Context, Result};
use eval::{Evaluation, Thresholds, EVALUATOR_VERSION};
use practice::labels::{describe_finding, match_events, parse_player_event, Annotated, KINDS};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;
use store::{Store, ValidationRun};

/// The player's view of a take: from a review of its report, or from a
/// label given before it.
struct Judgement {
    take_id: i64,
    rating: String,
    events: Vec<Annotated>,
    /// Findings the player marked as not a mistake (reviews only).
    disputed: Vec<Annotated>,
    held_out: bool,
}

/// Every judged take: the latest review of each, then the labels of takes
/// that have no review.
fn judgements(st: &Store) -> Result<Vec<Judgement>> {
    let parse = |json: &str, take_id: i64| -> Result<Vec<Annotated>> {
        serde_json::from_str(json).with_context(|| format!("judgement of take {take_id}"))
    };
    let mut out = Vec::new();
    for r in st.reviews()? {
        out.push(Judgement {
            take_id: r.take_id,
            events: parse(&r.events, r.take_id)?,
            disputed: parse(&r.disputed, r.take_id)?,
            rating: r.rating,
            held_out: r.held_out,
        });
    }
    for l in st.labels()? {
        if out.iter().any(|j| j.take_id == l.take_id) {
            continue;
        }
        out.push(Judgement {
            take_id: l.take_id,
            events: parse(&l.events, l.take_id)?,
            disputed: Vec::new(),
            rating: l.rating,
            held_out: l.held_out,
        });
    }
    Ok(out)
}

/// Ask the player for their own judgement of a take, before the report.
pub fn ask_label(st: &Store, take_id: i64, e: &Evaluation) -> Result<()> {
    if e.outcome.rating().is_none() {
        eprintln!("(The take is ungraded, so there is nothing to label.)");
        return Ok(());
    }
    eprintln!("\nBefore you see the report: how did that go?");
    let rating = loop {
        eprint!("  Your grade: [a]gain, [h]ard, [g]ood, [e]asy, or [s]kip labelling: ");
        let _ = std::io::stderr().flush();
        let Some(line) = input::read_line() else {
            eprintln!();
            eprintln!("  No answer; the take is saved without a label.");
            return Ok(());
        };
        match line.trim().to_ascii_lowercase().chars().next() {
            Some('a') => break "again",
            Some('h') => break "hard",
            Some('g') => break "good",
            Some('e') => break "easy",
            Some('s') => {
                eprintln!("  Not labelled.");
                return Ok(());
            }
            _ => eprintln!("  Type a, h, g, e or s."),
        }
    };
    eprintln!("  Slips you noticed, one per line; an empty line when done.");
    eprintln!("  The bar, optionally :beat, then what happened. For example:");
    eprintln!("    5 wrong    3:2 missed    7 extra    6:1 hes    4 stop    1 restart");
    eprintln!("  `pitch` is any wrong, missed or extra note; 5.2 is bar 5 on its second pass.");
    let mut events: Vec<Annotated> = Vec::new();
    loop {
        eprint!("  > ");
        let _ = std::io::stderr().flush();
        let Some(line) = input::read_line() else {
            eprintln!();
            break;
        };
        let line = line.trim();
        if line.is_empty() {
            break;
        }
        match parse_player_event(line) {
            Ok(a) => events.push(a),
            Err(err) => eprintln!("  {err}"),
        }
    }
    let held_out = st.insert_label(take_id, rating, &serde_json::to_string(&events)?, &now())?;
    eprintln!(
        "  Saved your label{}.\n",
        if held_out {
            "; this take is held out for the final check"
        } else {
            ""
        }
    );
    Ok(())
}

/// What the player and the evaluator must agree on, fixed before the final
/// check opens the held-out takes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Acceptance {
    pub min_tuning_takes: usize,
    pub min_held_out_takes: usize,
    /// Fraction of the player's slips the evaluator also found.
    pub event_recall: f64,
    /// Evaluator findings that are not the player's slips (false alarms),
    /// per take.
    pub unnoted_findings_per_take: f64,
    /// How far off a noted beat may be and still match.
    pub beat_tolerance: f64,
}

impl Default for Acceptance {
    fn default() -> Self {
        Acceptance {
            min_tuning_takes: 8,
            min_held_out_takes: 3,
            event_recall: 0.85,
            unnoted_findings_per_take: 0.5,
            beat_tolerance: 0.5,
        }
    }
}

#[derive(clap::Args)]
pub struct ValidateArgs {
    /// Open the held-out takes and give the verdict (do this once)
    #[arg(long = "final")]
    final_check: bool,
    /// Controlled corpus directory
    #[arg(long, default_value = "corpus")]
    corpus: PathBuf,
    /// Candidate grading thresholds as JSON (default: built in)
    #[arg(long)]
    thresholds: Option<PathBuf>,
    /// Acceptance thresholds as JSON (default: built in)
    #[arg(long)]
    acceptance: Option<PathBuf>,
    /// Takes per repertoire segment and profile in the synthetic sweep
    /// (0 leaves it out)
    #[arg(long, default_value_t = 4)]
    sweep_seeds: u64,
}

#[derive(Default, Serialize)]
struct Agreement {
    takes: usize,
    ungraded: usize,
    grade_agree: usize,
    /// (player, evaluator) -> count, disagreements only
    confusion: BTreeMap<String, usize>,
    noted: usize,
    found: usize,
    /// kind -> (noted, found)
    by_kind: BTreeMap<String, (usize, usize)>,
    unnoted: usize,
    #[serde(skip)]
    details: Vec<String>,
}

impl Agreement {
    fn graded(&self) -> usize {
        self.takes - self.ungraded
    }
    fn grade_rate(&self) -> Option<f64> {
        (self.graded() > 0).then(|| self.grade_agree as f64 / self.graded() as f64)
    }
    fn recall(&self) -> Option<f64> {
        (self.noted > 0).then(|| self.found as f64 / self.noted as f64)
    }
    fn unnoted_rate(&self) -> Option<f64> {
        (self.graded() > 0).then(|| self.unnoted as f64 / self.graded() as f64)
    }
    /// Grades are not gated: milestone 4 judges them.
    fn meets(&self, a: &Acceptance) -> bool {
        self.recall().is_none_or(|r| r >= a.event_recall)
            && self
                .unnoted_rate()
                .is_some_and(|r| r <= a.unnoted_findings_per_take)
    }
}

fn agreement(
    st: &Store,
    judged: &[Judgement],
    held_out: bool,
    th: &Thresholds,
    acc: &Acceptance,
) -> Result<Agreement> {
    let mut a = Agreement::default();
    for label in judged.iter().filter(|l| l.held_out == held_out) {
        a.takes += 1;
        let (row, raw) = st.take(label.take_id)?;
        let l = load_segment(st, row.segment_id)?;
        let e = pipeline::evaluate_take(&l, &raw, row.target_bpm, th);
        let got = outcome_name(&e.outcome);
        if e.outcome.rating().is_none() {
            a.ungraded += 1;
            continue;
        }
        let events = &label.events;
        let mut lines = Vec::new();
        if got == label.rating {
            a.grade_agree += 1;
        } else {
            *a.confusion
                .entry(format!("{}→{}", label.rating, got))
                .or_default() += 1;
            lines.push(format!("you said {}, the evaluator {got}", label.rating));
        }
        let (missing, unnoted) = match_events(events, &e.findings, acc.beat_tolerance);
        a.noted += events.len();
        a.found += events.len() - missing.len();
        a.unnoted += unnoted.len();
        for ev in events {
            let k = a.by_kind.entry(ev.kind.clone()).or_default();
            k.0 += 1;
            if !missing.iter().any(|m| std::ptr::eq(*m, ev)) {
                k.1 += 1;
            }
        }
        for m in &missing {
            lines.push(format!("your slip {}, not found", m.describe()));
        }
        for f in &unnoted {
            let disputed = label
                .disputed
                .iter()
                .any(|d| d.matches(f, acc.beat_tolerance));
            lines.push(if disputed {
                format!(
                    "found {}, which you marked as not a mistake",
                    describe_finding(f)
                )
            } else {
                format!(
                    "found {}, which is not one of your slips",
                    describe_finding(f)
                )
            });
        }
        if !lines.is_empty() {
            let mut d = format!(
                "take {} ({}, {}):",
                label.take_id,
                l.row.name,
                l.segment.describe(&l.score)
            );
            for line in lines {
                d += &format!("\n    {line}");
            }
            a.details.push(d);
        }
    }
    Ok(a)
}

fn mark(ok: bool) -> &'static str {
    if ok {
        "ok"
    } else {
        "NOT MET"
    }
}

fn pct(x: f64) -> String {
    format!("{:.0}%", x * 100.0)
}

fn print_agreement(a: &Agreement, acc: &Acceptance) {
    if a.ungraded > 0 {
        println!("    ({} ungraded takes left out)", a.ungraded);
    }
    match a.grade_rate() {
        Some(r) => println!(
            "    grade              {} of {} agree ({}; for information, milestone 4 judges grades)",
            a.grade_agree,
            a.graded(),
            pct(r),
        ),
        None => println!("    grade              no graded takes yet"),
    }
    match a.recall() {
        Some(r) => {
            println!(
                "    your slips         {} of {} found ({}, need {})  {}",
                a.found,
                a.noted,
                pct(r),
                pct(acc.event_recall),
                mark(r >= acc.event_recall)
            );
            let kinds: Vec<String> = KINDS
                .iter()
                .filter_map(|k| {
                    a.by_kind
                        .get(*k)
                        .map(|(n, f)| format!("{} {f}/{n}", k.replace('_', " ")))
                })
                .collect();
            println!("                       {}", kinds.join(", "));
        }
        None => println!("    your slips         none yet"),
    }
    if let Some(r) = a.unnoted_rate() {
        println!(
            "    false alarms       {:.2} per take (at most {})  {}",
            r,
            acc.unnoted_findings_per_take,
            mark(r <= acc.unnoted_findings_per_take)
        );
    }
    if !a.confusion.is_empty() {
        let c: Vec<String> = a
            .confusion
            .iter()
            .map(|(k, v)| format!("{k} ×{v}"))
            .collect();
        println!("    grades (you→evaluator): {}", c.join(", "));
    }
}

/// Returns whether every check that ran passed.
pub fn run(st: &Store, args: &ValidateArgs) -> Result<bool> {
    let th = pipeline::load_thresholds(args.thresholds.as_deref())?;
    let acc: Acceptance = match &args.acceptance {
        None => Acceptance::default(),
        Some(p) => serde_json::from_str(
            &std::fs::read_to_string(p).with_context(|| format!("reading {}", p.display()))?,
        )
        .with_context(|| format!("parsing acceptance thresholds {}", p.display()))?,
    };
    let judged = judgements(st)?;
    let held_count = judged.iter().filter(|l| l.held_out).count();
    let tuning_count = judged.len() - held_count;
    if args.final_check && held_count < acc.min_held_out_takes {
        bail!(
            "the final check needs at least {} held-out takes and there are {held_count}; keep recording takes in the desktop app (every fourth one is held out)",
            acc.min_held_out_takes
        );
    }

    println!("Milestone 1 validation (evaluator {EVALUATOR_VERSION})\n");
    let mut all_ok = true;

    // 1. Controlled corpus.
    if args.corpus.join("cases").is_dir() {
        let s = corpus::run(&args.corpus, true)?;
        let ok = s.failed.is_empty();
        all_ok &= ok;
        println!(
            "Controlled corpus   {} of {} cases pass  {}",
            s.passed,
            s.passed + s.failed.len(),
            mark(ok)
        );
        for (name, problems) in &s.failed {
            println!("    {name}: {}", problems.join("; "));
        }
    } else {
        println!(
            "Controlled corpus   skipped: no {} directory (run from the repository, or pass --corpus)",
            args.corpus.join("cases").display()
        );
    }

    // 2. The synthetic sweep over the repertoire.
    if args.sweep_seeds > 0 {
        let gate = sweep::Gate::default();
        println!(
            "Synthetic sweep     every repertoire segment, {} take{} each per profile",
            args.sweep_seeds,
            if args.sweep_seeds == 1 { "" } else { "s" }
        );
        for p in sweep::profiles(None)? {
            let s = sweep::sweep(p, args.sweep_seeds, None, &th)?;
            all_ok &= s.meets(&gate);
            sweep::print_stats(&s, p, &gate, "    ");
        }
        println!("    (`piano sweep` lists the failing takes)");
    } else {
        println!("Synthetic sweep     skipped (--sweep-seeds 0)");
    }

    // 3. Every stored take must replay to its stored evaluation, and its
    // grade must follow the rules.
    let (mut same, mut older, mut differ) = (0, 0, Vec::new());
    let (mut ruled, mut broken) = (0, Vec::new());
    for t in st.takes(None)? {
        let r = pipeline::reproduce(st, t.id)?;
        if r.stored.record.evaluator_version != EVALUATOR_VERSION {
            older += 1;
            continue;
        } else if r.diff.is_empty() {
            same += 1;
        } else {
            differ.push(format!("take {} differs in {}", t.id, r.diff.join(", ")));
        }
        let stored = pipeline::from_record(&r.stored.record)?;
        let th: Thresholds = serde_json::from_str(&r.stored.record.thresholds)?;
        let (_, raw) = st.take(t.id)?;
        ruled += 1;
        if let Some(why) = grade_rules::check(&stored, &raw, &th) {
            broken.push(format!("take {}: {why}", t.id));
        }
    }
    all_ok &= differ.is_empty();
    println!(
        "Replay              {same} stored takes reproduce exactly{}  {}",
        if older > 0 {
            format!(" ({older} from an older evaluator not compared)")
        } else {
            String::new()
        },
        mark(differ.is_empty())
    );
    for d in &differ {
        println!("    {d}");
    }
    all_ok &= broken.is_empty();
    println!(
        "Grade rules         {} of {ruled} stored grades follow them  {}",
        ruled - broken.len(),
        mark(broken.is_empty())
    );
    for b in &broken {
        println!("    {b}");
    }

    // 4. Agreement with the player.
    let tuning = agreement(st, &judged, false, &th, &acc)?;
    println!(
        "\nPlayer agreement, tuning takes ({tuning_count} judged, need {}; {held_count} held out{})",
        acc.min_tuning_takes,
        if args.final_check { "" } else { ", not opened" }
    );
    print_agreement(&tuning, &acc);

    let mut held = None;
    if args.final_check {
        let previous = st.final_checks()?;
        if let Some(first) = previous.first() {
            println!(
                "\nNote: the held-out takes were already opened on {} ({} final check(s)), so this check is no longer blind.",
                first.created_at,
                previous.len()
            );
        }
        let h = agreement(st, &judged, true, &th, &acc)?;
        println!("\nPlayer agreement, held-out takes ({held_count})");
        print_agreement(&h, &acc);
        held = Some(h);
    }

    let details: Vec<&String> = tuning
        .details
        .iter()
        .chain(held.iter().flat_map(|h| h.details.iter()))
        .collect();
    if !details.is_empty() {
        println!("\nWhere you and the evaluator differ (see `piano show TAKE` for a report):");
        for d in details {
            println!("  {d}");
        }
    }

    let tuning_ready = tuning_count >= acc.min_tuning_takes && tuning.meets(&acc);
    let verdict = match &held {
        Some(h) => {
            let passed = all_ok && h.graded() >= acc.min_held_out_takes && h.meets(&acc);
            println!(
                "\nVerdict: {}",
                if passed {
                    "milestone 1 passes; grading is reliable enough to schedule on."
                } else {
                    "not yet. Improve the evaluator or the thresholds on the tuning takes, record new takes, and run the final check again once there are new held-out takes."
                }
            );
            passed
        }
        None => {
            println!(
                "\nNext: {}",
                if !all_ok {
                    "fix the failing checks above."
                } else if tuning_count < acc.min_tuning_takes {
                    "record more takes in the desktop app, and correct any report that is wrong."
                } else if !tuning.meets(&acc) {
                    "tune the evaluator or try other thresholds with `--thresholds`, on the tuning takes only."
                } else if held_count < acc.min_held_out_takes {
                    "the tuning takes pass; keep recording until there are enough held-out takes."
                } else {
                    "the tuning takes pass; run `piano validate --final` once."
                }
            );
            all_ok && tuning_ready
        }
    };

    st.insert_validation_run(&ValidationRun {
        id: 0,
        created_at: now(),
        final_check: args.final_check,
        evaluator_version: EVALUATOR_VERSION.to_string(),
        thresholds: serde_json::to_string(&th)?,
        acceptance: serde_json::to_string(&acc)?,
        results: serde_json::to_string(&serde_json::json!({
            "checks_ok": all_ok,
            "tuning": tuning,
            "held_out": held,
        }))?,
        passed: verdict,
    })?;
    // Tuning progress is not a failure; failing checks and a failed final are.
    Ok(all_ok && (!args.final_check || verdict))
}
