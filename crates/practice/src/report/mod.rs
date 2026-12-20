//! The report of an evaluation. It opens with what went well and
//! describes the sound, not the fingers. [`render`] writes it as plain
//! text for the CLI; [`report_view`] lays it out for the desktop window.
//! Both phrase a finding or a tempo with the helpers here, so they say the
//! same thing in the same words.

mod text;
mod view;

pub use text::render;
pub use view::*;

use eval::{Finding, Metrics};
use midi_io::pitch_name;
use score::Hand;
use serde::Serialize;
use ts_rs::TS;

pub struct ReportContext {
    pub title: String,
    pub segment: String,
    pub take: Option<String>,
}

/// `0.082` as `8.2%`, `0.06` as `6%`, `0.973` as `97%`.
fn pct(x: f64) -> String {
    let p = x * 100.0;
    if p.abs() < 9.95 {
        let s = format!("{p:.1}");
        format!("{}%", s.strip_suffix(".0").unwrap_or(&s))
    } else {
        format!("{p:.0}%")
    }
}

/// `1.0 quarter note`, `0.6 quarter notes`. The evaluator measures time in
/// quarters whatever the meter, so a "beat" would be wrong in 6/8 or 2/2.
fn quarters(x: f64) -> String {
    let s = format!("{x:.1}");
    let plural = if s == "1.0" { "" } else { "s" };
    format!("{s} quarter note{plural}")
}

/// `24 of 26 notes right; 1 wrong, 1 missed, 1 extra.`
pub fn summary(m: &Metrics) -> String {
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

/// One finding in words, without its position.
pub fn finding_text(f: &Finding) -> String {
    match f {
        Finding::WrongNote {
            written, played, ..
        } => played_instead(*played, *written),
        Finding::MissedNote { written, .. } => not_played(*written),
        Finding::ExtraNote { played, .. } => format!("extra {}", pitch_name(*played)),
        Finding::Hesitation {
            excess_ms,
            excess_quarters,
            ..
        } => format!(
            "hesitation: {:.0} ms ({}) longer than written",
            excess_ms,
            quarters(*excess_quarters)
        ),
        Finding::Stop {
            gap_ms: Some(g), ..
        } => format!("stopped for {:.1} s, then went on", g / 1000.0),
        Finding::Stop { gap_ms: None, .. } => "stopped here; the rest was not played".into(),
        Finding::Restart { t_ms, notes, .. } => format!(
            "went back here at {:.1} s and started again ({notes} notes played twice)",
            t_ms / 1000.0
        ),
    }
}

/// Where a finding is: `bar 6 beat 2`, or `near bar 6 beat 2` for an extra
/// note, which has no written note of its own.
pub fn finding_place(f: &Finding) -> String {
    match f {
        Finding::ExtraNote { position, .. } => format!("near {position}"),
        f => f.position().to_string(),
    }
}

fn finding_hand(f: &Finding) -> Option<Hand> {
    match f {
        Finding::WrongNote { hand, .. } | Finding::MissedNote { hand, .. } => Some(*hand),
        _ => None,
    }
}

/// `played E4 instead of F4`
fn played_instead(played: u8, written: u8) -> String {
    format!(
        "played {} instead of {}",
        pitch_name(played),
        pitch_name(written)
    )
}

/// `F4 not played`
fn not_played(written: u8) -> String {
    format!("{} not played", pitch_name(written))
}

/// `92 bpm while playing`
fn while_playing(bpm: f64) -> String {
    format!("{bpm:.0} bpm while playing")
}

/// `97% of the 95 bpm target`
fn of_target(bpm: f64, target_bpm: f64) -> String {
    format!(
        "{} of the {target_bpm:.0} bpm target",
        pct(bpm / target_bpm)
    )
}

/// `88 bpm with pauses`, when pauses lowered the tempo by half a bpm or
/// more.
fn with_pauses(playing_bpm: f64, effective_bpm: f64) -> Option<String> {
    ((playing_bpm - effective_bpm).abs() >= 0.5)
        .then(|| format!("{effective_bpm:.0} bpm with pauses"))
}

/// `hands together` as `Hands together`, to open a sentence.
fn upper_first(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// `hands together within 12 ms on average`
fn hands_together(mean_abs_ms: f64) -> String {
    format!("hands together within {mean_abs_ms:.0} ms on average")
}

/// Which list of the report a finding goes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Section {
    /// Wrong, missed and extra notes.
    Notes,
    /// Hesitations, stops and restarts.
    Flow,
}

impl Section {
    pub fn of(f: &Finding) -> Section {
        match f {
            Finding::WrongNote { .. } | Finding::MissedNote { .. } | Finding::ExtraNote { .. } => {
                Section::Notes
            }
            _ => Section::Flow,
        }
    }
}
