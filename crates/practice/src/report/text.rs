//! The plain-text report, as the CLI prints it and a take's result holds
//! it.

use eval::{Evaluation, Finding, Outcome};
use score::Hand;
use std::fmt::Write;

use super::{
    finding_hand, finding_place, finding_text, hands_together, of_target, pct, summary,
    while_playing, with_pauses, ReportContext, Section,
};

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

    for (title, section) in [("Notes", Section::Notes), ("Flow", Section::Flow)] {
        let list: Vec<&Finding> = e
            .findings
            .iter()
            .filter(|f| Section::of(f) == section)
            .collect();
        if list.is_empty() {
            continue;
        }
        let _ = writeln!(s, "\n{title}");
        for f in list {
            let _ = writeln!(
                s,
                "  {:<26} {:<3} {}",
                finding_place(f),
                finding_hand(f).map(hand).unwrap_or(""),
                finding_text(f)
            );
        }
    }

    let _ = writeln!(s, "\nTiming");
    match (m.playing_bpm, m.effective_bpm) {
        (Some(p), Some(eff)) => {
            let _ = write!(s, "  {} ({})", while_playing(p), of_target(p, m.target_bpm));
            if let Some(w) = with_pauses(p, eff) {
                let _ = write!(s, ", {w}");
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
            "  {}; widest {:.0} ms at {}",
            hands_together(avg),
            max,
            at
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
