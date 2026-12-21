//! The grade: an FSRS rating from the metrics, with its reasons, or why the
//! take is ungraded.

use crate::metrics::percent;
use crate::{Metrics, Outcome, Rating, Thresholds};
use midi_io::RawTake;

pub(crate) fn rate(take: &RawTake, m: &Metrics, tempo_applies: bool, th: &Thresholds) -> Outcome {
    if !(m.target_bpm.is_finite() && m.target_bpm > 0.0) {
        return Outcome::Ungraded {
            reason: format!("invalid target tempo {} bpm", m.target_bpm),
        };
    }
    if let Some(f) = &take.capture_failure {
        return Outcome::Ungraded {
            reason: format!(
                "capture failure at {:.1} s: {}",
                f.at_us as f64 / 1e6,
                f.reason
            ),
        };
    }
    if m.played_notes == 0 {
        return Outcome::Ungraded {
            reason: "no notes were captured".into(),
        };
    }
    let pitch_errors = m.wrong + m.missed + m.extra;
    let allowed = th
        .pass_max_pitch_errors
        .max((th.pass_max_pitch_error_rate * m.notes_expected as f64).floor() as u32);
    let mut fails = Vec::new();
    if m.stops > 0 {
        fails.push("stopped".to_string());
    }
    if m.restarts > 0 {
        fails.push("restarted".to_string());
    }
    if pitch_errors > allowed {
        fails.push(format!(
            "{pitch_errors} pitch errors (passing allows {allowed})"
        ));
    }
    if m.hesitations > th.pass_max_hesitations {
        fails.push(format!(
            "{} hesitations (passing allows {})",
            m.hesitations, th.pass_max_hesitations
        ));
    }
    if let Some(r) = m.tempo_ratio {
        if r < th.pass_min_tempo_ratio {
            fails.push(format!(
                "tempo {:.0}% of target (passing needs {:.0}%)",
                r * 100.0,
                th.pass_min_tempo_ratio * 100.0
            ));
        }
    }
    if !fails.is_empty() {
        return Outcome::Graded {
            rating: Rating::Again,
            reasons: fails,
        };
    }
    // Without a measured tempo the take cannot show it was up to speed, so
    // it passes no better than Hard.
    let unmeasured = tempo_applies && m.tempo_ratio.is_none();
    let clean = pitch_errors == 0 && m.hesitations == 0 && !unmeasured;
    let ratio = m.tempo_ratio.unwrap_or(1.0);
    let even = m
        .timing_rms_quarters
        .is_none_or(|r| r <= th.easy_max_timing_rms_quarters);
    if clean && ratio >= th.easy_min_tempo_ratio && even {
        return Outcome::Graded {
            rating: Rating::Easy,
            reasons: vec!["clean, above target tempo, even timing".into()],
        };
    }
    if clean && ratio >= th.good_min_tempo_ratio {
        let mut reasons = vec!["clean at target tempo".to_string()];
        if let Some(rms) = m
            .timing_rms_quarters
            .filter(|_| ratio >= th.easy_min_tempo_ratio && !even)
        {
            reasons.push(format!(
                "timing off a steady pulse by {} of a quarter note on average (Easy allows {})",
                percent(rms),
                percent(th.easy_max_timing_rms_quarters)
            ));
        }
        return Outcome::Graded {
            rating: Rating::Good,
            reasons,
        };
    }
    let mut reasons = Vec::new();
    if pitch_errors > 0 {
        reasons.push(format!(
            "{pitch_errors} pitch error{}",
            if pitch_errors == 1 { "" } else { "s" }
        ));
    }
    if m.hesitations > 0 {
        reasons.push(format!(
            "{} hesitation{}",
            m.hesitations,
            if m.hesitations == 1 { "" } else { "s" }
        ));
    }
    if unmeasured {
        reasons.push("tempo could not be measured".into());
    } else if ratio < th.good_min_tempo_ratio {
        reasons.push(format!("tempo {:.0}% of target", ratio * 100.0));
    }
    Outcome::Graded {
        rating: Rating::Hard,
        reasons,
    }
}
