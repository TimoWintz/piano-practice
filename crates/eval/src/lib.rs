//! The evaluator: aligns a take to a segment, measures it and maps a cold
//! attempt to an FSRS rating.
//!
//! [`evaluate`] is a pure function of the expected notes, the raw take, the
//! target tempo and the [`Thresholds`]. Live capture and replay both call it,
//! so a stored take re-evaluated with the same inputs and the same
//! [`EVALUATOR_VERSION`] reproduces the same [`Evaluation`].
//!
//! Alignment sits behind the [`Aligner`] trait: [`evaluate`] uses the
//! [`DpAligner`], and [`evaluate_with`] takes any other.

mod align;
mod grade;
mod metrics;
mod restarts;
mod timing;
mod types;

pub use align::{Aligner, DpAligner, ExtraNote, NoteAlignment};
pub use types::*;

use align::{groups, Group};
use grade::rate;
use metrics::{hand_stats, hand_sync, pedal, r3};
use midi_io::{PlayedNote, RawTake};
use restarts::detect_restarts;
use score::{ExpectedNote, Hand};
use std::collections::BTreeSet;
use timing::{classify_gaps, group_spans, group_times, pauses, residuals, tempo};

/// Bump whenever a change can alter an alignment, metric or grade.
pub const EVALUATOR_VERSION: &str = "0.3.0";

/// Evaluate a take with the [`DpAligner`].
pub fn evaluate(
    expected: &[ExpectedNote],
    take: &RawTake,
    target_bpm: f64,
    th: &Thresholds,
) -> Evaluation {
    let aligner = DpAligner {
        chord_spread_ms: th.chord_spread_ms,
    };
    evaluate_with(&aligner, expected, take, target_bpm, th)
}

/// Evaluate a take with the given aligner. Everything after the alignment
/// (findings, metrics, grade) is computed from its [`NoteAlignment`] alone.
pub fn evaluate_with(
    aligner: &dyn Aligner,
    expected: &[ExpectedNote],
    take: &RawTake,
    target_bpm: f64,
    th: &Thresholds,
) -> Evaluation {
    let (played, pedal_changes) = take.notes_and_pedal();
    let groups = groups(expected);
    if groups.is_empty() {
        return nothing_to_play(take, played.len(), target_bpm, th);
    }
    let default_q_ms = 60000.0 / target_bpm.max(1.0);

    let res = aligner.align(expected, &played, default_q_ms);
    assert_eq!(
        res.matched.len(),
        expected.len(),
        "the aligner must give one entry per expected note"
    );
    let times = group_times(expected, &groups, &res, &played);
    let group_pos = |g: usize| expected[groups[g].notes[0]].position.clone();
    let reached: Vec<usize> = (0..groups.len()).filter(|&g| times[g].is_some()).collect();

    // Unplayed tail: after a capture failure, or a stop before the end.
    let tail_start = reached.last().map_or(0, |g| g + 1);
    let tail_len = groups.len() - tail_start;
    let capture_failed = take.capture_failure.is_some();
    let stopped_early =
        !capture_failed && !played.is_empty() && tail_len >= th.stop_trailing_groups.max(1);
    let tail_unplayed = capture_failed || stopped_early || played.is_empty();

    // Stops and hesitations between the onsets reached.
    let gaps = classify_gaps(&groups, &times, &reached, default_q_ms, th);
    let spans = group_spans(&groups, &res, &played);
    let pauses = pauses(&gaps, &reached, &spans, group_pos);

    // Notes, and the restarts among the extras.
    let tail = tail_unplayed.then_some(tail_start);
    let notes = aligned_notes(expected, &groups, &res, &played, tail);
    let mut extras = aligned_extras(&res, &played, &notes, &reached, &times);
    let restarts = detect_restarts(expected, &groups, &played, &notes, &mut extras, &times, th);

    // A gap that holds an abandoned attempt is explained by the restart; it
    // stays out of the playing tempo but is not also a stop or hesitation.
    let mut findings: Vec<Finding> = pauses
        .findings
        .into_iter()
        .zip(&pauses.spans)
        .filter(|(_, (a, b))| !restarts.iter().any(|r| r.3 >= *a && r.4 <= *b))
        .map(|(f, _)| f)
        .collect();
    if stopped_early {
        findings.push(Finding::Stop {
            position: group_pos(tail_start),
            gap_ms: None,
        });
    }
    for (g, t, n, _, _) in restarts {
        findings.push(Finding::Restart {
            position: group_pos(g),
            t_ms: r3(t),
            notes: n,
        });
    }
    findings.extend(note_findings(expected, &notes));
    for x in extras.iter().filter(|x| !x.in_restart) {
        findings.push(Finding::ExtraNote {
            position: group_pos(x.near_group),
            played: x.pitch,
            t_ms: x.t_ms,
        });
    }
    findings.sort_by(|a, b| {
        let (pa, pb) = (a.position(), b.position());
        pa.unfolded_measure
            .cmp(&pb.unfolded_measure)
            .then(pa.beat.total_cmp(&pb.beat))
            .then(a.kind().cmp(b.kind()))
    });

    // Timing and tempo.
    let residuals = residuals(&groups, &times, &reached, &gaps, th);
    let (playing_bpm, effective_bpm) = tempo(&groups, &times, &reached, pauses.excess_ms);
    let valid_target = target_bpm.is_finite() && target_bpm > 0.0;
    let tempo_ratio = playing_bpm
        .filter(|_| valid_target)
        .map(|b| r3(b / target_bpm));
    let play_q_ms = playing_bpm.map_or(gaps.global_q_ms, |b| 60000.0 / b);

    // Hands, articulation, dynamics, pedal.
    let (sync, spread_max) = hand_sync(expected, &groups, &notes, &played);
    let sync_max = sync
        .iter()
        .copied()
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
    let mut staccato_held = Vec::new();
    let mut hand = |h| {
        hand_stats(
            h,
            expected,
            &notes,
            &played,
            play_q_ms,
            th,
            &mut staccato_held,
        )
    };
    let (mut right, mut left) = (hand(Hand::Right), hand(Hand::Left));
    if take.by_ear() {
        // How hard the keys were struck was not heard. (Nor for how long:
        // the notes have no end, so no length was measured either.)
        for h in [&mut right, &mut left] {
            (h.velocity_mean, h.velocity_sd) = (None, None);
        }
    }
    let voicing = match (right.velocity_mean, left.velocity_mean) {
        (Some(r), Some(l)) => Some(r3(r - l)),
        _ => None,
    };
    let (pedal_presses, pedal_down_fraction) = pedal(&pedal_changes, take.end_us);

    let count = |s: NoteStatus| notes.iter().filter(|n| n.status == s).count() as u32;
    let count_f = |k: &str| findings.iter().filter(|f| f.kind() == k).count() as u32;
    let metrics = Metrics {
        notes_expected: expected.len() as u32,
        notes_correct: count(NoteStatus::Correct),
        wrong: count(NoteStatus::Wrong),
        missed: count(NoteStatus::Missed),
        extra: extras.iter().filter(|x| !x.in_restart).count() as u32,
        unplayed: count(NoteStatus::Unplayed),
        hesitations: count_f("hesitation"),
        stops: count_f("stop"),
        restarts: count_f("restart"),
        reached_end: !tail_unplayed,
        played_notes: played.len() as u32,
        take_ms: r3(take.end_us as f64 / 1000.0),
        target_bpm,
        playing_bpm,
        effective_bpm,
        tempo_ratio,
        timing_rms_quarters: residuals.rms_quarters,
        timing_max_quarters: residuals.max.map(|(_, r)| r3(r)),
        timing_max_at: residuals.max.map(|(g, _)| group_pos(g)),
        hand_sync_mean_abs_ms: (!sync.is_empty())
            .then(|| r3(sync.iter().map(|s| s.1.abs()).sum::<f64>() / sync.len() as f64)),
        hand_sync_max_abs_ms: sync_max.map(|s| r3(s.1.abs())),
        hand_sync_max_at: sync_max.map(|s| group_pos(s.0)),
        chord_spread_max_ms: spread_max.map(r3),
        right,
        left,
        voicing_velocity_diff: voicing,
        staccato_held,
        pedal_presses,
        pedal_down_fraction,
    };

    let group_timing = (0..groups.len())
        .map(|g| GroupTiming {
            group: g,
            position: group_pos(g),
            onset_q: r3(groups[g].onset_q),
            t_ms: times[g].map(r3),
            residual_ms: residuals.ms[g],
            residual_quarters: residuals.local[g].0,
            local_bpm: residuals.local[g].1,
            run_start: residuals.run_start[g],
        })
        .collect();

    // A single onset has no tempo to measure; anything longer must have one.
    let tempo_applies = groups.len() >= 2;
    let outcome = rate(take, &metrics, tempo_applies, th);
    Evaluation {
        evaluator_version: EVALUATOR_VERSION.to_string(),
        thresholds: th.clone(),
        alignment: Alignment {
            notes,
            extras,
            groups: group_timing,
        },
        findings,
        metrics,
        passages: passages(expected, &groups, &reached),
        outcome,
    }
}

/// The evaluation of a segment with no notes: there is no position to
/// report anything at.
fn nothing_to_play(take: &RawTake, played: usize, target_bpm: f64, th: &Thresholds) -> Evaluation {
    Evaluation {
        evaluator_version: EVALUATOR_VERSION.to_string(),
        thresholds: th.clone(),
        alignment: Alignment {
            notes: vec![],
            extras: vec![],
            groups: vec![],
        },
        findings: vec![],
        metrics: Metrics {
            played_notes: played as u32,
            take_ms: r3(take.end_us as f64 / 1000.0),
            target_bpm,
            ..Metrics::default()
        },
        passages: vec![],
        outcome: Outcome::Ungraded {
            reason: "the segment has no notes to play".into(),
        },
    }
}

/// Every expected note with what was played for it. With `tail`, the
/// groups from there on were never reached (a capture failure, or a stop
/// before the end): unplayed, not missed.
fn aligned_notes(
    expected: &[ExpectedNote],
    groups: &[Group],
    res: &NoteAlignment,
    played: &[PlayedNote],
    tail: Option<usize>,
) -> Vec<AlignedNote> {
    let mut notes: Vec<AlignedNote> = expected
        .iter()
        .map(|e| AlignedNote {
            occurrence: e.occurrence,
            group: 0,
            hand: e.hand,
            written: e.pitch,
            status: NoteStatus::Missed,
            played: None,
            played_pitch: None,
            t_ms: None,
        })
        .collect();
    for (g, grp) in groups.iter().enumerate() {
        for &e in &grp.notes {
            notes[e].group = g;
            if tail.is_some_and(|t| g >= t) {
                notes[e].status = NoteStatus::Unplayed;
            }
        }
    }
    for (e, p) in res.matched.iter().enumerate() {
        let Some(p) = *p else { continue };
        notes[e].status = if played[p].pitch == expected[e].pitch {
            NoteStatus::Correct
        } else {
            NoteStatus::Wrong
        };
        notes[e].played = Some(p);
        notes[e].played_pitch = Some(played[p].pitch);
        notes[e].t_ms = Some(r3(played[p].on_us as f64 / 1000.0));
    }
    notes
}

/// The played notes the aligner left over, each beside the onset it
/// placed it at, else the nearest onset reached; in the order played.
fn aligned_extras(
    res: &NoteAlignment,
    played: &[PlayedNote],
    notes: &[AlignedNote],
    reached: &[usize],
    times: &[Option<f64>],
) -> Vec<AlignedExtra> {
    let mut extras: Vec<AlignedExtra> = res
        .extras
        .iter()
        .map(|x| {
            let p = x.played;
            let t = played[p].on_us as f64 / 1000.0;
            let near = x.near.map(|e| notes[e].group).unwrap_or_else(|| {
                reached
                    .iter()
                    .copied()
                    .min_by(|&a, &b| {
                        (times[a].unwrap() - t)
                            .abs()
                            .total_cmp(&(times[b].unwrap() - t).abs())
                    })
                    .unwrap_or(0)
            });
            AlignedExtra {
                played: p,
                pitch: played[p].pitch,
                t_ms: r3(t),
                near_group: near,
                in_restart: false,
            }
        })
        .collect();
    extras.sort_by_key(|x| x.played);
    extras
}

/// A finding for each wrong and missed note.
fn note_findings<'a>(
    expected: &'a [ExpectedNote],
    notes: &'a [AlignedNote],
) -> impl Iterator<Item = Finding> + 'a {
    notes.iter().enumerate().filter_map(|(e, n)| {
        let position = expected[e].position.clone();
        match n.status {
            NoteStatus::Wrong => Some(Finding::WrongNote {
                position,
                hand: n.hand,
                occurrence: n.occurrence,
                written: n.written,
                played: n.played_pitch.unwrap(),
                t_ms: n.t_ms.unwrap(),
            }),
            NoteStatus::Missed => Some(Finding::MissedNote {
                position,
                hand: n.hand,
                occurrence: n.occurrence,
                written: n.written,
            }),
            _ => None,
        }
    })
}

/// The passage a take reached, for exposure logging: from its first onset
/// reached to its last.
fn passages(expected: &[ExpectedNote], groups: &[Group], reached: &[usize]) -> Vec<Passage> {
    let (Some(&a), Some(&b)) = (reached.first(), reached.last()) else {
        return vec![];
    };
    let from = expected[groups[a].notes[0]].position.clone();
    let to = expected[groups[b].notes[0]].position.clone();
    let written: BTreeSet<usize> = (a..=b)
        .flat_map(|g| groups[g].notes.iter().map(|&e| expected[e].measure))
        .collect();
    vec![Passage {
        unfolded_from: from.unfolded_measure,
        unfolded_to: to.unfolded_measure,
        from,
        to,
        written_measures: written.into_iter().collect(),
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use midi_io::PlayedNote;
    use score::{NoteId, OccurrenceId, Position, Q};

    #[test]
    fn ratings_are_read_whatever_their_case() {
        assert_eq!("good".parse(), Ok(Rating::Good));
        assert_eq!("Again".parse(), Ok(Rating::Again));
        assert!("meh".parse::<Rating>().is_err());
    }

    #[test]
    fn a_clean_take_without_a_measured_tempo_is_at_best_hard() {
        let th = Thresholds::default();
        let m = Metrics {
            notes_expected: 8,
            notes_correct: 8,
            played_notes: 8,
            reached_end: true,
            target_bpm: 100.0,
            tempo_ratio: None,
            ..Metrics::default()
        };
        let take = RawTake::default();
        let Outcome::Graded { rating, reasons } = rate(&take, &m, true, &th) else {
            panic!("ungraded");
        };
        assert_eq!(rating, Rating::Hard);
        assert_eq!(reasons, ["tempo could not be measured"]);
        // A single chord has no tempo to measure and still passes cleanly.
        assert_eq!(rate(&take, &m, false, &th).rating(), Some(Rating::Good));
        // With a tempo, the same take is Good.
        let m = Metrics {
            tempo_ratio: Some(1.0),
            ..m
        };
        assert_eq!(rate(&take, &m, true, &th).rating(), Some(Rating::Good));
    }

    #[test]
    fn equally_good_restart_splits_go_to_the_one_after_the_pause() {
        // C E four times over, then G A, B C, one quarter note each.
        let line = [60u8, 64, 60, 64, 60, 64, 60, 64, 67, 69, 71, 72];
        let expected: Vec<ExpectedNote> = line
            .iter()
            .enumerate()
            .map(|(i, &pitch)| ExpectedNote {
                occurrence: OccurrenceId {
                    note: NoteId(i as u32),
                    pass: 1,
                },
                pitch,
                hand: Hand::Right,
                onset: Q::from_integer(i as i64),
                duration: Q::from_integer(1),
                staccato: false,
                measure: i / 4,
                position: Position {
                    bar: (i / 4 + 1).to_string(),
                    beat: (i % 4 + 1) as f64,
                    pass: 1,
                    repeated: false,
                    unfolded_measure: i / 4,
                },
            })
            .collect();
        let groups = groups(&expected);
        // The first eight notes, a second's pause, then back to the fifth
        // and on to the end.
        let mut on_ms: Vec<f64> = (0..8).map(|i| 500.0 + 600.0 * i as f64).collect();
        let again = 500.0 + 600.0 * 8.0 + 1000.0;
        on_ms.extend((0..8).map(|k| again + 600.0 * k as f64));
        let pitches: Vec<u8> = line[..8].iter().chain(&line[4..]).copied().collect();
        let played: Vec<PlayedNote> = on_ms
            .iter()
            .zip(&pitches)
            .map(|(&t, &pitch)| PlayedNote {
                pitch,
                velocity: 64,
                channel: 0,
                on_us: (t * 1000.0) as u64,
                off_us: None,
            })
            .collect();
        // Written notes 0..4 take the first four played, 4..12 the replay;
        // the abandoned attempt's last four notes are extra. Split there,
        // the run fits three ways with no edits: all of it the abandoned
        // attempt, all of it the replay, or half and half.
        let assigned: Vec<usize> = (0..4).chain(8..16).collect();
        let aligned: Vec<AlignedNote> = expected
            .iter()
            .zip(&assigned)
            .enumerate()
            .map(|(e, (n, &p))| AlignedNote {
                occurrence: n.occurrence,
                group: e,
                hand: n.hand,
                written: n.pitch,
                status: NoteStatus::Correct,
                played: Some(p),
                played_pitch: Some(played[p].pitch),
                t_ms: Some(on_ms[p]),
            })
            .collect();
        let mut extras: Vec<AlignedExtra> = (4..8)
            .map(|p| AlignedExtra {
                played: p,
                pitch: played[p].pitch,
                t_ms: on_ms[p],
                near_group: 4,
                in_restart: false,
            })
            .collect();
        let times: Vec<Option<f64>> = assigned.iter().map(|&p| Some(on_ms[p])).collect();
        let restarts = detect_restarts(
            &expected,
            &groups,
            &played,
            &aligned,
            &mut extras,
            &times,
            &Thresholds::default(),
        );
        assert_eq!(restarts.len(), 1);
        // Back to the fifth note (bar 2), when the replay began.
        assert_eq!((restarts[0].0, restarts[0].1), (4, again));
        assert!(extras.iter().all(|x| x.in_restart));
    }
}
