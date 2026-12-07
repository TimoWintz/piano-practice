//! The evaluator: aligns a take to a segment, measures it and maps a cold
//! attempt to an FSRS rating.
//!
//! [`evaluate`] is a pure function of the expected notes, the raw take, the
//! target tempo and the [`Thresholds`]. Live capture and replay both call it,
//! so a stored take re-evaluated with the same inputs and the same
//! [`EVALUATOR_VERSION`] reproduces the same [`Evaluation`].

mod align;

use align::{align, groups, AlignResult, Group, TempoMap};
use midi_io::{PlayedNote, RawTake};
use score::{ExpectedNote, Hand, OccurrenceId, Position};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;

/// Bump whenever a change can alter an alignment, metric or grade.
pub const EVALUATOR_VERSION: &str = "0.1.1";

/// Quarters on each side of an anchor that smooth the second pass's tempo map.
const TEMPO_WINDOW_Q: f64 = 3.0;

/// Detection and grading thresholds. Stored with every evaluation so grades
/// can be recalibrated and recomputed from the raw metrics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Thresholds {
    /// Notes of one written chord may arrive this far apart (ms).
    pub chord_spread_ms: f64,
    /// A hesitation needs the gap to be this many times the written interval...
    pub hesitation_min_ratio: f64,
    /// ...and longer than written by at least this many quarters...
    pub hesitation_min_quarters: f64,
    /// ...and by at least this many milliseconds.
    pub hesitation_min_ms: f64,
    /// A gap longer than written by this many quarters (and ms) is a stop.
    pub stop_min_quarters: f64,
    pub stop_min_ms: f64,
    /// This many unplayed groups at the end of a take mean the player stopped.
    pub stop_trailing_groups: usize,
    /// Extra notes repeating at least this many written notes mean a restart.
    pub restart_min_notes: usize,
    /// Neighbouring intervals on each side used to estimate local tempo.
    pub tempo_window: usize,
    /// Passing standard: pitch errors allowed (the larger of the two limits).
    pub pass_max_pitch_errors: u32,
    pub pass_max_pitch_error_rate: f64,
    pub pass_max_hesitations: u32,
    /// Passing standard: minimum tempo as a fraction of the target.
    pub pass_min_tempo_ratio: f64,
    /// Good: clean at this fraction of the target tempo or faster.
    pub good_min_tempo_ratio: f64,
    /// Easy: clean, at least this fraction of the target, with even timing.
    pub easy_min_tempo_ratio: f64,
    pub easy_max_timing_rms_quarters: f64,
    /// A staccato note held longer than this fraction of its value is reported.
    pub staccato_max_ratio: f64,
}

impl Default for Thresholds {
    fn default() -> Self {
        Thresholds {
            chord_spread_ms: 120.0,
            hesitation_min_ratio: 1.35,
            hesitation_min_quarters: 0.4,
            hesitation_min_ms: 180.0,
            stop_min_quarters: 4.0,
            stop_min_ms: 2500.0,
            stop_trailing_groups: 2,
            restart_min_notes: 4,
            tempo_window: 3,
            pass_max_pitch_errors: 2,
            pass_max_pitch_error_rate: 0.05,
            pass_max_hesitations: 1,
            pass_min_tempo_ratio: 0.6,
            good_min_tempo_ratio: 0.97,
            easy_min_tempo_ratio: 1.05,
            easy_max_timing_rms_quarters: 0.06,
            staccato_max_ratio: 0.7,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rating {
    Again,
    Hard,
    Good,
    Easy,
}

impl fmt::Display for Rating {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Rating::Again => "Again",
            Rating::Hard => "Hard",
            Rating::Good => "Good",
            Rating::Easy => "Easy",
        })
    }
}

impl std::str::FromStr for Rating {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s.to_ascii_lowercase().as_str() {
            "again" => Ok(Rating::Again),
            "hard" => Ok(Rating::Hard),
            "good" => Ok(Rating::Good),
            "easy" => Ok(Rating::Easy),
            _ => Err(format!("unknown rating {s:?}")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum Outcome {
    Graded {
        rating: Rating,
        reasons: Vec<String>,
    },
    Ungraded {
        reason: String,
    },
}

impl Outcome {
    pub fn rating(&self) -> Option<Rating> {
        match self {
            Outcome::Graded { rating, .. } => Some(*rating),
            Outcome::Ungraded { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NoteStatus {
    Correct,
    Wrong,
    Missed,
    /// After the take stopped or the capture failed.
    Unplayed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AlignedNote {
    pub occurrence: OccurrenceId,
    pub group: usize,
    pub hand: Hand,
    pub written: u8,
    pub status: NoteStatus,
    /// Index into the take's played notes.
    pub played: Option<usize>,
    pub played_pitch: Option<u8>,
    pub t_ms: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AlignedExtra {
    pub played: usize,
    pub pitch: u8,
    pub t_ms: f64,
    pub near_group: usize,
    /// Part of a detected restart rather than a stray note.
    pub in_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GroupTiming {
    pub group: usize,
    pub position: Position,
    pub onset_q: f64,
    /// Mean onset of the played notes aligned to this group.
    pub t_ms: Option<f64>,
    /// Deviation from the local tempo fitted on neighbouring onsets.
    pub residual_ms: Option<f64>,
    /// The same deviation in quarters of the local tempo: what the evenness
    /// of the timing (`timing_rms_quarters`) is measured from.
    #[serde(default)]
    pub residual_quarters: Option<f64>,
    /// The local tempo fitted on neighbouring onsets, in quarters a minute.
    #[serde(default)]
    pub local_bpm: Option<f64>,
    /// The first onset after a stop, hesitation or restart: the local tempo
    /// is fitted afresh from here, so it does not run across the gap.
    #[serde(default)]
    pub run_start: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Alignment {
    pub notes: Vec<AlignedNote>,
    pub extras: Vec<AlignedExtra>,
    pub groups: Vec<GroupTiming>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Finding {
    WrongNote {
        position: Position,
        hand: Hand,
        occurrence: OccurrenceId,
        written: u8,
        played: u8,
        t_ms: f64,
    },
    MissedNote {
        position: Position,
        hand: Hand,
        occurrence: OccurrenceId,
        written: u8,
    },
    ExtraNote {
        position: Position,
        played: u8,
        t_ms: f64,
    },
    Hesitation {
        position: Position,
        gap_ms: f64,
        expected_ms: f64,
        excess_ms: f64,
        excess_quarters: f64,
    },
    /// The player stopped: mid-passage (`gap_ms` set) or before the end.
    Stop {
        position: Position,
        gap_ms: Option<f64>,
    },
    Restart {
        position: Position,
        t_ms: f64,
        notes: usize,
    },
}

impl Finding {
    pub fn position(&self) -> &Position {
        match self {
            Finding::WrongNote { position, .. }
            | Finding::MissedNote { position, .. }
            | Finding::ExtraNote { position, .. }
            | Finding::Hesitation { position, .. }
            | Finding::Stop { position, .. }
            | Finding::Restart { position, .. } => position,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Finding::WrongNote { .. } => "wrong_note",
            Finding::MissedNote { .. } => "missed_note",
            Finding::ExtraNote { .. } => "extra_note",
            Finding::Hesitation { .. } => "hesitation",
            Finding::Stop { .. } => "stop",
            Finding::Restart { .. } => "restart",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HandStats {
    pub duration_ratio_median: Option<f64>,
    pub velocity_mean: Option<f64>,
    pub velocity_sd: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Metrics {
    pub notes_expected: u32,
    pub notes_correct: u32,
    pub wrong: u32,
    pub missed: u32,
    pub extra: u32,
    pub unplayed: u32,
    pub hesitations: u32,
    pub stops: u32,
    pub restarts: u32,
    pub reached_end: bool,
    pub played_notes: u32,
    pub take_ms: f64,
    pub target_bpm: f64,
    /// Tempo while playing, with hesitations and stops taken out.
    pub playing_bpm: Option<f64>,
    /// First to last onset, pauses included.
    pub effective_bpm: Option<f64>,
    pub tempo_ratio: Option<f64>,
    pub timing_rms_quarters: Option<f64>,
    pub timing_max_quarters: Option<f64>,
    pub timing_max_at: Option<Position>,
    /// Right-hand minus left-hand onset where both hands strike together.
    pub hand_sync_mean_abs_ms: Option<f64>,
    pub hand_sync_max_abs_ms: Option<f64>,
    pub hand_sync_max_at: Option<Position>,
    pub chord_spread_max_ms: Option<f64>,
    pub right: HandStats,
    pub left: HandStats,
    /// Right-hand mean velocity minus left-hand.
    pub voicing_velocity_diff: Option<f64>,
    pub staccato_held: Vec<Position>,
    pub pedal_presses: u32,
    pub pedal_down_fraction: f64,
}

/// A stretch of the score the player actually reached, for exposure logging.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Passage {
    pub from: Position,
    pub to: Position,
    pub unfolded_from: usize,
    pub unfolded_to: usize,
    pub written_measures: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Evaluation {
    pub evaluator_version: String,
    pub thresholds: Thresholds,
    pub alignment: Alignment,
    pub findings: Vec<Finding>,
    pub metrics: Metrics,
    pub passages: Vec<Passage>,
    pub outcome: Outcome,
}

/// `0.082` as `8.2%`, `0.06` as `6%`.
fn percent(x: f64) -> String {
    let s = format!("{:.1}", x * 100.0);
    format!("{}%", s.strip_suffix(".0").unwrap_or(&s))
}

fn r3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

fn median(mut v: Vec<f64>) -> Option<f64> {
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

pub fn evaluate(
    expected: &[ExpectedNote],
    take: &RawTake,
    target_bpm: f64,
    th: &Thresholds,
) -> Evaluation {
    let (played, pedal) = take.notes_and_pedal();
    let groups = groups(expected);
    if groups.is_empty() {
        // Nothing to align against: no position to report anything at.
        return Evaluation {
            evaluator_version: EVALUATOR_VERSION.to_string(),
            thresholds: th.clone(),
            alignment: Alignment {
                notes: vec![],
                extras: vec![],
                groups: vec![],
            },
            findings: vec![],
            metrics: Metrics {
                played_notes: played.len() as u32,
                take_ms: r3(take.end_us as f64 / 1000.0),
                target_bpm,
                ..Metrics::default()
            },
            passages: vec![],
            outcome: Outcome::Ungraded {
                reason: "the segment has no notes to play".into(),
            },
        };
    }
    let default_q_ms = 60000.0 / target_bpm.max(1.0);

    // Pass 1: pitch only. Pass 2: with a tempo map fitted to pass 1.
    let first = align(expected, &groups, &played, th.chord_spread_ms, None);
    let anchors = group_times(&groups, &first, &played, true);
    let map = TempoMap::smoothed(
        anchors
            .iter()
            .enumerate()
            .filter_map(|(g, t)| t.map(|t| (groups[g].onset_q, t)))
            .collect(),
        default_q_ms,
        TEMPO_WINDOW_Q,
    );
    let res = align(expected, &groups, &played, th.chord_spread_ms, Some(&map));
    let times = group_times(&groups, &res, &played, false);

    let group_pos = |g: usize| expected[groups[g].notes[0]].position.clone();
    let reached: Vec<usize> = (0..groups.len()).filter(|&g| times[g].is_some()).collect();

    // Unplayed tail: after a capture failure, or a stop before the end.
    let last_reached = reached.last().copied();
    let tail_start = last_reached.map_or(0, |g| g + 1);
    let tail_len = groups.len() - tail_start;
    let capture_failed = take.capture_failure.is_some();
    let stopped_early =
        !capture_failed && !played.is_empty() && tail_len >= th.stop_trailing_groups.max(1);
    let tail_unplayed = capture_failed || stopped_early || played.is_empty();

    let mut findings: Vec<Finding> = Vec::new();

    // Gaps between consecutive reached groups.
    struct Gap {
        from_ms: f64,
        to: usize,
        exp_q: f64,
        act_ms: f64,
    }
    let gaps: Vec<Gap> = reached
        .windows(2)
        .map(|w| Gap {
            from_ms: times[w[0]].unwrap(),
            to: w[1],
            exp_q: groups[w[1]].onset_q - groups[w[0]].onset_q,
            act_ms: times[w[1]].unwrap() - times[w[0]].unwrap(),
        })
        .collect();
    let ratios: Vec<Option<f64>> = gaps
        .iter()
        .map(|g| (g.act_ms > 0.0 && g.exp_q > 0.0).then(|| g.act_ms / g.exp_q))
        .collect();
    let global_q_ms = median(ratios.iter().flatten().copied().collect()).unwrap_or(default_q_ms);
    let mut flagged = vec![false; gaps.len()];
    let mut excess_total = 0.0;
    let mut local_q_ms_at = vec![global_q_ms; gaps.len()];
    // (index into findings, gap start, gap end) for stops and hesitations.
    let mut gap_findings: Vec<(usize, f64, f64)> = Vec::new();
    for (i, gap) in gaps.iter().enumerate() {
        let lo = i.saturating_sub(th.tempo_window);
        let hi = (i + th.tempo_window).min(gaps.len() - 1);
        let neighbours: Vec<f64> = (lo..=hi)
            .filter(|&j| j != i)
            .filter_map(|j| ratios[j])
            .collect();
        // With no neighbouring intervals, the player's own overall tempo is
        // the only fair reference; the target is not.
        let q_ms = median(neighbours).unwrap_or(global_q_ms);
        local_q_ms_at[i] = q_ms;
        let expected_ms = gap.exp_q * q_ms;
        let excess = gap.act_ms - expected_ms;
        let pos = group_pos(gap.to);
        let span = (findings.len(), gap.from_ms, gap.from_ms + gap.act_ms);
        if excess >= (th.stop_min_quarters * q_ms).max(th.stop_min_ms) {
            gap_findings.push(span);
            flagged[i] = true;
            excess_total += excess;
            findings.push(Finding::Stop {
                position: pos,
                gap_ms: Some(r3(gap.act_ms)),
            });
        } else if gap.act_ms >= th.hesitation_min_ratio * expected_ms
            && excess >= (th.hesitation_min_quarters * q_ms).max(th.hesitation_min_ms)
        {
            gap_findings.push(span);
            flagged[i] = true;
            excess_total += excess;
            findings.push(Finding::Hesitation {
                position: pos,
                gap_ms: r3(gap.act_ms),
                expected_ms: r3(expected_ms),
                excess_ms: r3(excess),
                excess_quarters: r3(excess / q_ms),
            });
        }
    }
    if stopped_early {
        findings.push(Finding::Stop {
            position: group_pos(tail_start),
            gap_ms: None,
        });
    }

    // Notes.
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
    let mut extras: Vec<AlignedExtra> = Vec::new();
    for (g, gm) in res.groups.iter().enumerate() {
        for &e in &groups[g].notes {
            notes[e].group = g;
            if tail_unplayed && g >= tail_start {
                notes[e].status = NoteStatus::Unplayed;
            }
        }
        for &(e, p) in gm.correct.iter().chain(gm.wrong.iter()) {
            notes[e].status = if played[p].pitch == expected[e].pitch {
                NoteStatus::Correct
            } else {
                NoteStatus::Wrong
            };
            notes[e].played = Some(p);
            notes[e].played_pitch = Some(played[p].pitch);
            notes[e].t_ms = Some(r3(played[p].on_us as f64 / 1000.0));
        }
        for &p in &gm.extra {
            extras.push(AlignedExtra {
                played: p,
                pitch: played[p].pitch,
                t_ms: r3(played[p].on_us as f64 / 1000.0),
                near_group: g,
                in_restart: false,
            });
        }
    }
    for &p in &res.skipped {
        let t = played[p].on_us as f64 / 1000.0;
        let near = reached
            .iter()
            .copied()
            .min_by(|&a, &b| {
                (times[a].unwrap() - t)
                    .abs()
                    .total_cmp(&(times[b].unwrap() - t).abs())
            })
            .unwrap_or(0);
        extras.push(AlignedExtra {
            played: p,
            pitch: played[p].pitch,
            t_ms: r3(t),
            near_group: near,
            in_restart: false,
        });
    }
    extras.sort_by_key(|x| x.played);

    // Restarts: a run of extra notes that replays written material.
    let restarts = detect_restarts(expected, &groups, &played, &notes, &mut extras, &times, th);
    // A gap that holds an abandoned attempt is explained by the restart; it
    // stays out of the playing tempo but is not also a stop or hesitation.
    let mut drop: Vec<usize> = gap_findings
        .iter()
        .filter(|(_, a, b)| restarts.iter().any(|r| r.3 >= *a && r.4 <= *b))
        .map(|(k, _, _)| *k)
        .collect();
    drop.sort_unstable();
    for k in drop.into_iter().rev() {
        findings.remove(k);
    }
    for (g, t, n, _, _) in restarts {
        findings.push(Finding::Restart {
            position: group_pos(g),
            t_ms: r3(t),
            notes: n,
        });
    }

    for (e, n) in notes.iter().enumerate() {
        let pos = expected[e].position.clone();
        match n.status {
            NoteStatus::Wrong => findings.push(Finding::WrongNote {
                position: pos,
                hand: n.hand,
                occurrence: n.occurrence,
                written: n.written,
                played: n.played_pitch.unwrap(),
                t_ms: n.t_ms.unwrap(),
            }),
            NoteStatus::Missed => findings.push(Finding::MissedNote {
                position: pos,
                hand: n.hand,
                occurrence: n.occurrence,
                written: n.written,
            }),
            _ => {}
        }
    }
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

    // Timing residuals around the local tempo, within stretches between
    // flagged gaps.
    let mut residual = vec![None; groups.len()];
    let mut local = vec![(None, None); groups.len()];
    let mut residual_q: Vec<(usize, f64)> = Vec::new();
    let mut runs: Vec<Vec<usize>> = vec![];
    if !reached.is_empty() {
        runs.push(vec![reached[0]]);
        for (i, gap) in gaps.iter().enumerate() {
            if flagged[i] {
                runs.push(vec![]);
            }
            runs.last_mut().unwrap().push(gap.to);
        }
    }
    let mut run_start = vec![false; groups.len()];
    for run in runs.iter().skip(1) {
        run_start[run[0]] = true;
    }
    for run in &runs {
        for (k, &g) in run.iter().enumerate() {
            let lo = k.saturating_sub(th.tempo_window);
            let hi = (k + th.tempo_window).min(run.len() - 1);
            let pts: Vec<(f64, f64)> = (lo..=hi)
                .filter(|&j| j != k)
                .map(|j| (groups[run[j]].onset_q, times[run[j]].unwrap()))
                .collect();
            if let Some((a, b)) = fit_line(&pts) {
                if b > 0.0 {
                    let r = times[g].unwrap() - (a + b * groups[g].onset_q);
                    residual[g] = Some(r3(r));
                    residual_q.push((g, r / b));
                    local[g] = (Some(r3(r / b)), Some(r3(60000.0 / b)));
                }
            }
        }
    }
    let timing_rms = (!residual_q.is_empty()).then(|| {
        r3((residual_q.iter().map(|(_, r)| r * r).sum::<f64>() / residual_q.len() as f64).sqrt())
    });
    let timing_max = residual_q
        .iter()
        .copied()
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));

    // Tempo.
    let (playing_bpm, effective_bpm) = match (reached.first(), reached.last()) {
        (Some(&a), Some(&b)) if b != a => {
            let q = groups[b].onset_q - groups[a].onset_q;
            let ms = times[b].unwrap() - times[a].unwrap();
            let playing = ms - excess_total;
            (
                (playing > 0.0).then(|| r3(60000.0 * q / playing)),
                (ms > 0.0).then(|| r3(60000.0 * q / ms)),
            )
        }
        _ => (None, None),
    };
    let valid_target = target_bpm.is_finite() && target_bpm > 0.0;
    let tempo_ratio = playing_bpm
        .filter(|_| valid_target)
        .map(|b| r3(b / target_bpm));
    let play_q_ms = playing_bpm.map_or(global_q_ms, |b| 60000.0 / b);

    // Hands, articulation, dynamics.
    let mut sync: Vec<(usize, f64)> = Vec::new();
    let mut spread_max: Option<f64> = None;
    for (g, gm) in res.groups.iter().enumerate() {
        let onsets = |h: Hand| -> Vec<f64> {
            gm.correct
                .iter()
                .filter(|(e, _)| expected[*e].hand == h)
                .map(|(_, p)| played[*p].on_us as f64 / 1000.0)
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
    let sync_max = sync
        .iter()
        .copied()
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
    let mut staccato_held = Vec::new();
    let hand_stats = |h: Hand, staccato_held: &mut Vec<Position>| -> HandStats {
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
    };
    let right = hand_stats(Hand::Right, &mut staccato_held);
    let left = hand_stats(Hand::Left, &mut staccato_held);
    let voicing = match (right.velocity_mean, left.velocity_mean) {
        (Some(r), Some(l)) => Some(r3(r - l)),
        _ => None,
    };

    // Pedal.
    let mut presses = 0;
    let mut down_us = 0u64;
    let mut down_since: Option<u64> = None;
    for c in &pedal {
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
        down_us += take.end_us.saturating_sub(s);
    }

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
        timing_rms_quarters: timing_rms,
        timing_max_quarters: timing_max.map(|(_, r)| r3(r)),
        timing_max_at: timing_max.map(|(g, _)| group_pos(g)),
        hand_sync_mean_abs_ms: (!sync.is_empty())
            .then(|| r3(sync.iter().map(|s| s.1.abs()).sum::<f64>() / sync.len() as f64)),
        hand_sync_max_abs_ms: sync_max.map(|s| r3(s.1.abs())),
        hand_sync_max_at: sync_max.map(|s| group_pos(s.0)),
        chord_spread_max_ms: spread_max.map(r3),
        right,
        left,
        voicing_velocity_diff: voicing,
        staccato_held,
        pedal_presses: presses,
        pedal_down_fraction: if take.end_us > 0 {
            r3(down_us as f64 / take.end_us as f64)
        } else {
            0.0
        },
    };

    // Passages reached, for exposure logging.
    let passages = match (reached.first(), reached.last()) {
        (Some(&a), Some(&b)) => {
            let from = group_pos(a);
            let to = group_pos(b);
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
        _ => vec![],
    };

    let group_timing = (0..groups.len())
        .map(|g| GroupTiming {
            group: g,
            position: group_pos(g),
            onset_q: r3(groups[g].onset_q),
            t_ms: times[g].map(r3),
            residual_ms: residual[g],
            residual_quarters: local[g].0,
            local_bpm: local[g].1,
            run_start: run_start[g],
        })
        .collect();

    let outcome = rate(take, &metrics, th);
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
        passages,
        outcome,
    }
}

/// Mean onset (ms) of the played notes aligned to each group.
fn group_times(
    groups: &[Group],
    res: &AlignResult,
    played: &[PlayedNote],
    correct_only: bool,
) -> Vec<Option<f64>> {
    (0..groups.len())
        .map(|g| {
            let gm = &res.groups[g];
            let ps: Vec<usize> = if correct_only {
                gm.correct.iter().map(|x| x.1).collect()
            } else {
                gm.correct
                    .iter()
                    .chain(gm.wrong.iter())
                    .map(|x| x.1)
                    .collect()
            };
            (!ps.is_empty()).then(|| {
                ps.iter()
                    .map(|&p| played[p].on_us as f64 / 1000.0)
                    .sum::<f64>()
                    / ps.len() as f64
            })
        })
        .collect()
}

fn fit_line(pts: &[(f64, f64)]) -> Option<(f64, f64)> {
    if pts.len() < 2 {
        return None;
    }
    let n = pts.len() as f64;
    let mx = pts.iter().map(|p| p.0).sum::<f64>() / n;
    let my = pts.iter().map(|p| p.1).sum::<f64>() / n;
    let sxx: f64 = pts.iter().map(|p| (p.0 - mx).powi(2)).sum();
    if sxx <= 1e-12 {
        return None;
    }
    let sxy: f64 = pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let b = sxy / sxx;
    Some((my - b * mx, b))
}

/// Find runs of extra notes that replay written material. Returns (group
/// where the replay starts, time of the jump back, notes in the run, run
/// start and end in ms) and marks those
/// extras as part of a restart.
fn detect_restarts(
    expected: &[ExpectedNote],
    groups: &[Group],
    played: &[PlayedNote],
    aligned: &[AlignedNote],
    extras: &mut [AlignedExtra],
    times: &[Option<f64>],
    th: &Thresholds,
) -> Vec<(usize, f64, usize, f64, f64)> {
    let need = th.restart_min_notes.max(2);
    // Group each aligned played note belongs to.
    let mut played_group: Vec<Option<usize>> = vec![None; played.len()];
    for n in aligned {
        if let Some(p) = n.played {
            played_group[p] = Some(n.group);
        }
    }
    // Written pitches in order, chords low to high, with their group.
    let mut written: Vec<(u8, usize)> = Vec::new();
    for (g, grp) in groups.iter().enumerate() {
        let mut ps: Vec<u8> = grp.notes.iter().map(|&e| expected[e].pitch).collect();
        ps.sort();
        written.extend(ps.into_iter().map(|p| (p, g)));
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < extras.len() {
        let mut j = i + 1;
        while j < extras.len() && extras[j].played == extras[j - 1].played + 1 {
            j += 1;
        }
        if j - i >= need {
            // Chord clusters in time, low to high.
            let mut seq: Vec<u8> = Vec::new();
            let mut k = i;
            while k < j {
                let start = played[extras[k].played].on_us;
                let mut l = k;
                let mut cluster = Vec::new();
                while l < j
                    && played[extras[l].played].on_us - start
                        <= (th.chord_spread_ms * 1000.0) as u64
                {
                    cluster.push(extras[l].pitch);
                    l += 1;
                }
                cluster.sort();
                seq.extend(cluster);
                k = l;
            }
            let prefix = &seq[..need];
            // Repeated material matches in several places (one per pass).
            // Take the match nearest the aligned notes around the run: the
            // next one played after it, else the last one before it.
            let (first_p, last_p) = (extras[i].played, extras[j - 1].played);
            let anchor = (last_p + 1..played.len())
                .find_map(|p| played_group[p])
                .or_else(|| (0..first_p).rev().find_map(|p| played_group[p]));
            let candidates = written
                .windows(need)
                .enumerate()
                .filter(|(_, w)| w.iter().map(|x| x.0).eq(prefix.iter().copied()))
                .map(|(k, _)| k);
            let best = match anchor {
                Some(a) => candidates.min_by(|&x, &y| {
                    let d = |k: usize| (groups[written[k].1].onset_q - groups[a].onset_q).abs();
                    d(x).total_cmp(&d(y))
                }),
                None => candidates.min(),
            };
            if let Some(w) = best {
                for x in extras[i..j].iter_mut() {
                    x.in_restart = true;
                }
                // The jump back happens where the played order goes backwards in
                // the score: at the start of the run if the run is the repeat, or
                // right after it if the run was the abandoned first attempt.
                let run_start = played[extras[i].played].on_us;
                let g = written[w].1;
                let first_attempt = times[g].is_some_and(|t| t > run_start as f64 / 1000.0);
                let at = match (first_attempt, played.get(extras[j - 1].played + 1)) {
                    (true, Some(next)) => next.on_us,
                    _ => run_start,
                };
                let run_end = played[last_p].on_us as f64 / 1000.0;
                out.push((
                    g,
                    at as f64 / 1000.0,
                    j - i,
                    run_start as f64 / 1000.0,
                    run_end,
                ));
            }
        }
        i = j;
    }
    out
}

fn rate(take: &RawTake, m: &Metrics, th: &Thresholds) -> Outcome {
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
    let clean = pitch_errors == 0 && m.hesitations == 0;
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
                "timing off a steady pulse by {} of a beat on average (Easy allows {})",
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
    if ratio < th.good_min_tempo_ratio {
        reasons.push(format!("tempo {:.0}% of target", ratio * 100.0));
    }
    Outcome::Graded {
        rating: Rating::Hard,
        reasons,
    }
}
