//! The milestone 1 grading rules, written out a second time.
//!
//! Milestone 1 does not judge whether the grades are the right ones; that
//! waits for milestone 4, which measures how well they predict later
//! attempts. It checks only that every grade follows the rules from what the
//! evaluation reports: its findings, counted here by kind, and the tempo
//! and timing metrics. A grade that does not is a bug in the evaluator, or
//! findings and metrics that disagree.

use eval::{Evaluation, Finding, Thresholds};
use midi_io::RawTake;

/// The grade the rules give, from the evaluation's findings and metrics:
/// `again`, `hard`, `good`, `easy` or `ungraded`.
pub fn rule_grade(e: &Evaluation, take: &RawTake, th: &Thresholds) -> &'static str {
    let m = &e.metrics;
    if !(m.target_bpm.is_finite() && m.target_bpm > 0.0)
        || take.capture_failure.is_some()
        || m.played_notes == 0
        || m.notes_expected == 0
    {
        return "ungraded";
    }
    let count = |want: fn(&Finding) -> bool| e.findings.iter().filter(|f| want(f)).count() as u32;
    let pitch = count(|f| {
        matches!(
            f,
            Finding::WrongNote { .. } | Finding::MissedNote { .. } | Finding::ExtraNote { .. }
        )
    });
    let hesitations = count(|f| matches!(f, Finding::Hesitation { .. }));
    let stops = count(|f| matches!(f, Finding::Stop { .. }));
    let restarts = count(|f| matches!(f, Finding::Restart { .. }));

    // Passing standard.
    let allowed = th
        .pass_max_pitch_errors
        .max((th.pass_max_pitch_error_rate * m.notes_expected as f64).floor() as u32);
    let too_slow = m.tempo_ratio.is_some_and(|r| r < th.pass_min_tempo_ratio);
    if stops > 0
        || restarts > 0
        || pitch > allowed
        || hesitations > th.pass_max_hesitations
        || too_slow
    {
        return "again";
    }
    // Above it.
    let clean = pitch == 0 && hesitations == 0;
    let ratio = m.tempo_ratio.unwrap_or(1.0);
    let even = m
        .timing_rms_quarters
        .is_none_or(|r| r <= th.easy_max_timing_rms_quarters);
    if clean && ratio >= th.easy_min_tempo_ratio && even {
        "easy"
    } else if clean && ratio >= th.good_min_tempo_ratio {
        "good"
    } else {
        "hard"
    }
}

/// Why a grade breaks the rules, if it does.
pub fn check(e: &Evaluation, take: &RawTake, th: &Thresholds) -> Option<String> {
    let want = rule_grade(e, take, th);
    let got = crate::corpus::outcome_name(&e.outcome);
    let m = &e.metrics;
    let mut why = Vec::new();
    if got != want {
        why.push(format!("graded {got}, the rules give {want}"));
    }
    // The counts the evaluator graded on must be its findings.
    let count = |k: &str| e.findings.iter().filter(|f| f.kind() == k).count() as u32;
    for (name, metric, kind) in [
        ("wrong notes", m.wrong, "wrong_note"),
        ("missed notes", m.missed, "missed_note"),
        ("extra notes", m.extra, "extra_note"),
        ("hesitations", m.hesitations, "hesitation"),
        ("stops", m.stops, "stop"),
        ("restarts", m.restarts, "restart"),
    ] {
        if metric != count(kind) {
            why.push(format!("{metric} {name} counted, {} reported", count(kind)));
        }
    }
    (!why.is_empty()).then(|| why.join("; "))
}
