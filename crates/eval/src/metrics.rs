//! The take's measurements beyond its timing: how the hands sit together,
//! note lengths and dynamics per hand, and the pedal; and the small
//! statistics the evaluator shares.

use crate::align::Group;
use crate::{AlignedNote, HandStats, NoteStatus, Thresholds};
use midi_io::{PedalChange, PlayedNote};
use score::{ExpectedNote, Hand, Position};

/// How far apart the hands played each onset both hands play (the right's
/// mean onset minus the left's, in ms, by group), and the widest spread of
/// one hand's chord.
pub(crate) fn hand_sync(
    expected: &[ExpectedNote],
    groups: &[Group],
    notes: &[AlignedNote],
    played: &[PlayedNote],
) -> (Vec<(usize, f64)>, Option<f64>) {
    let mut sync: Vec<(usize, f64)> = Vec::new();
    let mut spread_max: Option<f64> = None;
    for (g, grp) in groups.iter().enumerate() {
        let onsets = |h: Hand| -> Vec<f64> {
            grp.notes
                .iter()
                .filter(|&&e| expected[e].hand == h && notes[e].status == NoteStatus::Correct)
                .map(|&e| played[notes[e].played.unwrap()].on_us as f64 / 1000.0)
                .collect()
        };
        let (r, l) = (onsets(Hand::Right), onsets(Hand::Left));
        if !r.is_empty() && !l.is_empty() {
            let mr = r.iter().sum::<f64>() / r.len() as f64;
            let ml = l.iter().sum::<f64>() / l.len() as f64;
            sync.push((g, mr - ml));
        }
        for v in [&r, &l] {
            if v.len() >= 2 {
                let s = v.iter().cloned().fold(f64::MIN, f64::max)
                    - v.iter().cloned().fold(f64::MAX, f64::min);
                spread_max = Some(spread_max.map_or(s, |m: f64| m.max(s)));
            }
        }
    }
    (sync, spread_max)
}

/// One hand's note lengths and dynamics over the notes it played right,
/// note lengths against the written ones at the playing tempo (`play_q_ms`
/// to the quarter note). Staccato notes held too long are added to
/// `staccato_held`.
pub(crate) fn hand_stats(
    h: Hand,
    expected: &[ExpectedNote],
    notes: &[AlignedNote],
    played: &[PlayedNote],
    play_q_ms: f64,
    th: &Thresholds,
    staccato_held: &mut Vec<Position>,
) -> HandStats {
    let mut ratios = Vec::new();
    let mut vels = Vec::new();
    for (e, n) in notes.iter().enumerate() {
        if n.status != NoteStatus::Correct || n.hand != h {
            continue;
        }
        let p = &played[n.played.unwrap()];
        vels.push(p.velocity as f64);
        if let Some(off) = p.off_us {
            let written_ms = score::q_to_f64(expected[e].duration) * play_q_ms;
            if written_ms > 0.0 {
                let ratio = off.saturating_sub(p.on_us) as f64 / 1000.0 / written_ms;
                ratios.push(ratio);
                if expected[e].staccato && ratio > th.staccato_max_ratio {
                    staccato_held.push(expected[e].position.clone());
                }
            }
        }
    }
    let (velocity_mean, velocity_sd) = mean_sd(&vels);
    HandStats {
        duration_ratio_median: median(ratios).map(r3),
        velocity_mean,
        velocity_sd,
    }
}

/// How often the sustain pedal went down, and the share of the take
/// (`end_us` long) it was held for.
pub(crate) fn pedal(changes: &[PedalChange], end_us: u64) -> (u32, f64) {
    let mut presses = 0;
    let mut down_us = 0u64;
    let mut down_since: Option<u64> = None;
    for c in changes {
        let down = c.value >= 64;
        match (down, down_since) {
            (true, None) => {
                presses += 1;
                down_since = Some(c.t_us);
            }
            (false, Some(s)) => {
                down_us += c.t_us.saturating_sub(s);
                down_since = None;
            }
            _ => {}
        }
    }
    if let Some(s) = down_since {
        down_us += end_us.saturating_sub(s);
    }
    let fraction = if end_us > 0 {
        r3(down_us as f64 / end_us as f64)
    } else {
        0.0
    };
    (presses, fraction)
}

/// `0.082` as `8.2%`, `0.06` as `6%`.
pub(crate) fn percent(x: f64) -> String {
    let s = format!("{:.1}", x * 100.0);
    format!("{}%", s.strip_suffix(".0").unwrap_or(&s))
}

pub(crate) fn r3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

pub(crate) fn median(mut v: Vec<f64>) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    Some(if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    })
}

fn mean_sd(v: &[f64]) -> (Option<f64>, Option<f64>) {
    if v.is_empty() {
        return (None, None);
    }
    let m = v.iter().sum::<f64>() / v.len() as f64;
    let sd = (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len() as f64).sqrt();
    (Some(r3(m)), Some(r3(sd)))
}
