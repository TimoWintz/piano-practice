//! Plain-text report of an evaluation. It opens with what went well and
//! describes the sound, not the fingers.

use eval::{Evaluation, Finding, Metrics, Outcome};
use score::{pitch_name, Hand, Position};
use std::fmt::Write;

pub struct ReportContext {
    pub title: String,
    pub segment: String,
    pub take: Option<String>,
}

fn pct(x: f64) -> String {
    let p = x * 100.0;
    if p.abs() < 9.95 {
        format!("{:.1}%", p)
    } else {
        format!("{:.0}%", p)
    }
}

/// `1.0 quarter note`, `0.6 quarter notes`. The evaluator measures time in
/// quarters whatever the meter, so a "beat" would be wrong in 6/8 or 2/2.
fn quarters(x: f64) -> String {
    let s = format!("{x:.1}");
    let plural = if s == "1.0" { "" } else { "s" };
    format!("{s} quarter note{plural}")
}

fn hand(h: Hand) -> &'static str {
    h.short()
}

pub fn render(ctx: &ReportContext, e: &Evaluation) -> String {
    let m = &e.metrics;
    let mut s = String::new();
    let _ = writeln!(s, "{} — {}", ctx.title, ctx.segment);
    if let Some(t) = &ctx.take {
        let _ = writeln!(s, "{t}");
    }
    let _ = writeln!(s);

    match &e.outcome {
        Outcome::Graded { rating, reasons } => {
            let _ = writeln!(s, "Grade: {rating} — {}", reasons.join("; "));
        }
        Outcome::Ungraded { reason } => {
            let _ = writeln!(s, "Ungraded: {reason}");
        }
    }
    let _ = writeln!(s, "  {}", summary(m));
    if let Some(p) = e.passages.first() {
        let _ = writeln!(s, "  Reached {} to {}.", p.from, p.to);
    } else {
        let _ = writeln!(s, "  No passage of the segment was reached.");
    }

    let pitch: Vec<&Finding> = e
        .findings
        .iter()
        .filter(|f| {
            matches!(
                f,
                Finding::WrongNote { .. } | Finding::MissedNote { .. } | Finding::ExtraNote { .. }
            )
        })
        .collect();
    let flow: Vec<&Finding> = e
        .findings
        .iter()
        .filter(|f| {
            matches!(
                f,
                Finding::Hesitation { .. } | Finding::Stop { .. } | Finding::Restart { .. }
            )
        })
        .collect();

    if !pitch.is_empty() {
        let _ = writeln!(s, "\nNotes");
        for f in pitch {
            let line = match f {
                Finding::WrongNote {
                    position,
                    hand: h,
                    written,
                    played,
                    ..
                } => row(
                    position,
                    Some(*h),
                    &format!(
                        "played {} instead of {}",
                        pitch_name(*played),
                        pitch_name(*written)
                    ),
                ),
                Finding::MissedNote {
                    position,
                    hand: h,
                    written,
                    ..
                } => row(
                    position,
                    Some(*h),
                    &format!("{} not played", pitch_name(*written)),
                ),
                Finding::ExtraNote {
                    position, played, ..
                } => row_near(position, &format!("extra {}", pitch_name(*played))),
                _ => unreachable!(),
            };
            let _ = writeln!(s, "{line}");
        }
    }
    if !flow.is_empty() {
        let _ = writeln!(s, "\nFlow");
        for f in flow {
            let line = match f {
                Finding::Hesitation { position, excess_ms, excess_quarters, .. } => row(
                    position,
                    None,
                    &format!("hesitation: {:.0} ms ({}) longer than written", excess_ms, quarters(*excess_quarters)),
                ),
                Finding::Stop { position, gap_ms: Some(g) } => {
                    row(position, None, &format!("stopped for {:.1} s, then went on", g / 1000.0))
                }
                Finding::Stop { position, gap_ms: None } => row(position, None, "stopped here; the rest was not played"),
                Finding::Restart { position, t_ms, notes } => row(
                    position,
                    None,
                    &format!("went back to here at {:.1} s and started again ({notes} notes played twice)", t_ms / 1000.0),
                ),
                _ => unreachable!(),
            };
            let _ = writeln!(s, "{line}");
        }
    }

    let _ = writeln!(s, "\nTiming");
    match (m.playing_bpm, m.effective_bpm) {
        (Some(p), Some(eff)) => {
            let _ = write!(
                s,
                "  {:.0} bpm while playing ({} of the {:.0} bpm target)",
                p,
                pct(p / m.target_bpm),
                m.target_bpm
            );
            if (p - eff).abs() >= 0.5 {
                let _ = write!(s, ", {:.0} bpm with pauses", eff);
            }
            let _ = writeln!(s);
        }
        _ => {
            let _ = writeln!(s, "  too few notes to measure tempo");
        }
    }
    if let (Some(rms), Some(max), Some(at)) = (
        m.timing_rms_quarters,
        m.timing_max_quarters,
        &m.timing_max_at,
    ) {
        let _ = writeln!(
            s,
            "  onsets within {} of a quarter note of a steady pulse on average (Easy needs {} or less); largest {} at {}",
            pct(rms),
            pct(e.thresholds.easy_max_timing_rms_quarters),
            pct(max.abs()),
            at
        );
    }
    if let (Some(avg), Some(max), Some(at)) = (
        m.hand_sync_mean_abs_ms,
        m.hand_sync_max_abs_ms,
        &m.hand_sync_max_at,
    ) {
        let _ = writeln!(
            s,
            "  hands together within {:.0} ms on average; widest {:.0} ms at {}",
            avg, max, at
        );
    }
    if let Some(sp) = m.chord_spread_max_ms {
        let _ = writeln!(s, "  chords spread by at most {:.0} ms", sp);
    }

    let mut touch = Vec::new();
    for (name, h) in [("RH", &m.right), ("LH", &m.left)] {
        if let Some(r) = h.duration_ratio_median {
            touch.push(format!(
                "{name} notes held {} of their written length",
                pct(r)
            ));
        }
    }
    for (name, h) in [("RH", &m.right), ("LH", &m.left)] {
        if let (Some(v), Some(sd)) = (h.velocity_mean, h.velocity_sd) {
            touch.push(format!("{name} velocity {:.0} ± {:.0}", v, sd));
        }
    }
    if let Some(d) = m.voicing_velocity_diff {
        if d.abs() >= 1.0 {
            touch.push(format!(
                "right hand {:.0} {} than the left",
                d.abs(),
                if d > 0.0 { "louder" } else { "softer" }
            ));
        }
    }
    for p in &m.staccato_held {
        touch.push(format!("staccato at {p} sounded held"));
    }
    if m.pedal_presses > 0 {
        touch.push(format!(
            "pedal pressed {} times, down {} of the take",
            m.pedal_presses,
            pct(m.pedal_down_fraction)
        ));
    }
    if !touch.is_empty() {
        let _ = writeln!(s, "\nTouch");
        for t in touch {
            let _ = writeln!(s, "  {t}");
        }
    }
    s
}

fn summary(m: &Metrics) -> String {
    let mut parts = vec![format!(
        "{} of {} notes right",
        m.notes_correct, m.notes_expected
    )];
    if m.hesitations == 0 && m.stops == 0 && m.restarts == 0 && m.reached_end {
        parts.push("no hesitations".into());
    }
    let errors = m.wrong + m.missed + m.extra;
    if errors > 0 {
        let mut e = Vec::new();
        if m.wrong > 0 {
            e.push(format!("{} wrong", m.wrong));
        }
        if m.missed > 0 {
            e.push(format!("{} missed", m.missed));
        }
        if m.extra > 0 {
            e.push(format!("{} extra", m.extra));
        }
        parts.push(e.join(", "));
    }
    if m.unplayed > 0 {
        parts.push(format!("{} not reached", m.unplayed));
    }
    format!("{}.", parts.join("; "))
}

fn row(p: &Position, h: Option<Hand>, text: &str) -> String {
    format!(
        "  {:<26} {:<3} {}",
        p.to_string(),
        h.map(hand).unwrap_or(""),
        text
    )
}

fn row_near(p: &Position, text: &str) -> String {
    format!("  {:<26} {:<3} {}", format!("near {p}"), "", text)
}
