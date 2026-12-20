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

use align::{groups, mean_onset_ms, Group};
pub use align::{Aligner, DpAligner, ExtraNote, NoteAlignment};
use midi_io::{PlayedNote, RawTake};
use score::{ExpectedNote, Hand, OccurrenceId, Position};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;
use ts_rs::TS;

/// Bump whenever a change can alter an alignment, metric or grade.
pub const EVALUATOR_VERSION: &str = "0.3.0";

/// Detection and grading thresholds. Stored with every evaluation so grades
/// can be recalibrated and recomputed from the raw metrics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Rating {
    Again,
    Hard,
    Good,
    Easy,
}

impl Rating {
    /// The rating as the log stores it: `again`, `hard`, `good` or `easy`.
    pub fn as_str(self) -> &'static str {
        match self {
            Rating::Again => "again",
            Rating::Hard => "hard",
            Rating::Good => "good",
            Rating::Easy => "easy",
        }
    }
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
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
    /// The grade as the log stores it, or `ungraded`.
    pub fn name(&self) -> &'static str {
        self.rating().map_or("ungraded", Rating::as_str)
    }

    pub fn rating(&self) -> Option<Rating> {
        match self {
            Outcome::Graded { rating, .. } => Some(*rating),
            Outcome::Ungraded { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum NoteStatus {
    Correct,
    Wrong,
    Missed,
    /// After the take stopped or the capture failed.
    Unplayed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct AlignedExtra {
    pub played: usize,
    pub pitch: u8,
    pub t_ms: f64,
    pub near_group: usize,
    /// Part of a detected restart rather than a stray note.
    pub in_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct Alignment {
    pub notes: Vec<AlignedNote>,
    pub extras: Vec<AlignedExtra>,
    pub groups: Vec<GroupTiming>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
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

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct HandStats {
    pub duration_ratio_median: Option<f64>,
    pub velocity_mean: Option<f64>,
    pub velocity_sd: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct Passage {
    pub from: Position,
    pub to: Position,
    pub unfolded_from: usize,
    pub unfolded_to: usize,
    pub written_measures: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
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

    // Each gap is measured against the local tempo of its neighbours, leaving
    // out neighbours that are themselves hesitations or stops: otherwise
    // pauses close together raise each other's reference and hide one
    // another. Which gaps those are depends on the references, so classify,
    // re-estimate without the gaps flagged, and repeat until nothing changes.
    #[derive(Clone, Copy, PartialEq)]
    enum GapKind {
        Even,
        Hesitation,
        Stop,
    }
    let classify = |gap: &Gap, q_ms: f64| {
        let expected_ms = gap.exp_q * q_ms;
        let excess = gap.act_ms - expected_ms;
        if excess >= (th.stop_min_quarters * q_ms).max(th.stop_min_ms) {
            GapKind::Stop
        } else if gap.act_ms >= th.hesitation_min_ratio * expected_ms
            && excess >= (th.hesitation_min_quarters * q_ms).max(th.hesitation_min_ms)
        {
            GapKind::Hesitation
        } else {
            GapKind::Even
        }
    };
    let mut kinds = vec![GapKind::Even; gaps.len()];
    let mut q_ms_at = vec![global_q_ms; gaps.len()];
    // Leaving flagged gaps out usually lowers a reference and so only adds
    // flags. Across a tempo change it can also raise one (a pause in a fast
    // passage can be shorter than the slow passage's notes) and clear a flag,
    // so the rounds are capped. On exit `kinds` is always the classification
    // under `q_ms_at`.
    for _ in 0..8 {
        let flagged = |j: usize| kinds[j] != GapKind::Even;
        // With every neighbour flagged or none at all, the player's own tempo
        // over the unflagged gaps is the only fair reference; the target is not.
        let fallback = median(
            (0..gaps.len())
                .filter(|&j| !flagged(j))
                .filter_map(|j| ratios[j])
                .collect(),
        )
        .unwrap_or(global_q_ms);
        let refs: Vec<f64> = (0..gaps.len())
            .map(|i| {
                let lo = i.saturating_sub(th.tempo_window);
                let hi = (i + th.tempo_window).min(gaps.len() - 1);
                let neighbours: Vec<f64> = (lo..=hi)
                    .filter(|&j| j != i && !flagged(j))
                    .filter_map(|j| ratios[j])
                    .collect();
                median(neighbours).unwrap_or(fallback)
            })
            .collect();
        let next: Vec<GapKind> = gaps
            .iter()
            .zip(&refs)
            .map(|(g, &q)| classify(g, q))
            .collect();
        q_ms_at = refs;
        if next == kinds {
            break;
        }
        kinds = next;
    }
    let flagged: Vec<bool> = kinds.iter().map(|&k| k != GapKind::Even).collect();
    let mut excess_total = 0.0;
    // (index into findings, gap start, gap end) for stops and hesitations.
    // A gap spans from the first note of the chord before it to the last of
    // the chord after it, not between their mean onsets: a run of extras
    // always lies between two aligned notes, and with a rolled chord either
    // can fall on the far side of its chord's mean.
    let mut gap_findings: Vec<(usize, f64, f64)> = Vec::new();
    let spans = group_spans(&groups, &res, &played);
    for (i, gap) in gaps.iter().enumerate() {
        let q_ms = q_ms_at[i];
        let expected_ms = gap.exp_q * q_ms;
        let excess = gap.act_ms - expected_ms;
        let pos = group_pos(gap.to);
        let from = reached[i];
        let start = spans[from].map_or(gap.from_ms, |s| s.0.min(gap.from_ms));
        let end = spans[gap.to].map_or(gap.from_ms + gap.act_ms, |s| {
            s.1.max(gap.from_ms + gap.act_ms)
        });
        let span = (findings.len(), start, end);
        match kinds[i] {
            GapKind::Even => continue,
            GapKind::Stop => findings.push(Finding::Stop {
                position: pos,
                gap_ms: Some(r3(gap.act_ms)),
            }),
            GapKind::Hesitation => findings.push(Finding::Hesitation {
                position: pos,
                gap_ms: r3(gap.act_ms),
                expected_ms: r3(expected_ms),
                excess_ms: r3(excess),
                excess_quarters: r3(excess / q_ms),
            }),
        }
        gap_findings.push(span);
        excess_total += excess;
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
    for (g, grp) in groups.iter().enumerate() {
        for &e in &grp.notes {
            notes[e].group = g;
            if tail_unplayed && g >= tail_start {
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
    let mut extras: Vec<AlignedExtra> = res
        .extras
        .iter()
        .map(|x| {
            let p = x.played;
            let t = played[p].on_us as f64 / 1000.0;
            // Beside the note the aligner placed it, else the nearest onset.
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
        passages,
        outcome,
    }
}

/// Mean onset (ms) of the played notes aligned to each group: right pitches
/// first, then wrong ones.
fn group_times(
    expected: &[ExpectedNote],
    groups: &[Group],
    res: &NoteAlignment,
    played: &[PlayedNote],
) -> Vec<Option<f64>> {
    groups
        .iter()
        .map(|grp| {
            let with = |right: bool| {
                grp.notes.iter().filter_map(move |&e| {
                    res.matched[e].filter(|&p| (played[p].pitch == expected[e].pitch) == right)
                })
            };
            mean_onset_ms(played, with(true).chain(with(false)))
        })
        .collect()
}

/// Earliest and latest onset, in ms, of the played notes matched to each
/// group.
fn group_spans(
    groups: &[Group],
    res: &NoteAlignment,
    played: &[PlayedNote],
) -> Vec<Option<(f64, f64)>> {
    groups
        .iter()
        .map(|grp| {
            grp.notes
                .iter()
                .filter_map(|&e| res.matched[e])
                .map(|p| played[p].on_us as f64 / 1000.0)
                .fold(None, |acc: Option<(f64, f64)>, t| {
                    Some(acc.map_or((t, t), |(lo, hi)| (lo.min(t), hi.max(t))))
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

/// Longest run of extras whose replay is searched for across the whole
/// segment when no aligned note follows it.
const RESTART_FREE_END_MAX_NOTES: usize = 64;

/// Edit distance from `a` to the best-matching prefix of `b`, and how much
/// of `b` that prefix takes. `b` should be at most a few notes longer than
/// `a`. Each element of `rows` gets the same for the first `i` notes of `a`
/// (pushed in order, `rows[i]` for `a[..i]`).
fn prefix_edits(a: &[u8], b: &[u8], rows: &mut Vec<(usize, usize)>) {
    rows.clear();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    let best = |row: &[usize]| {
        // Least edits; on a tie, the longer prefix of `b`.
        let mut m = (row[0], 0);
        for (t, &c) in row.iter().enumerate() {
            if c <= m.0 {
                m = (c, t);
            }
        }
        m
    };
    rows.push(best(&prev));
    for &x in a {
        cur[0] = prev[0] + 1;
        for (t, &y) in b.iter().enumerate() {
            cur[t + 1] = (prev[t] + usize::from(x != y))
                .min(prev[t + 1] + 1)
                .min(cur[t] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
        rows.push(best(&prev));
    }
}

/// Find runs of extra notes that replay written material. Returns (group
/// where the replay starts, time of the jump back, notes in the run, run
/// start and end in ms) and marks those extras as part of a restart.
///
/// The aligner keeps one attempt at each passage, so a restart leaves a run
/// of extras between two aligned notes: the end of the abandoned attempt,
/// which carries on from the aligned note before the run, then the start of
/// the replay, which leads into the aligned note after it. At the end of the
/// take, with no aligned note after the run, the replay can end anywhere,
/// but then it must be at least `restart_min_notes` long and start on a
/// downbeat, so a few stray notes after the last one are not taken for a
/// restart. Either part can be empty, and each can hold
/// slips: up to one note in four of the run may be wrong, left out or added.
/// Where several splits fit equally well, as when bars repeat, the one after
/// the longest pause is taken: that is where the player went back. Where the
/// run's neighbours give no such split, a run whose first notes repeat
/// written material exactly anywhere in the segment still counts.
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
    // Written pitches in order, chords low to high, with their group, and
    // where each group starts in that order.
    let mut written: Vec<(u8, usize)> = Vec::new();
    let mut group_at: Vec<usize> = Vec::with_capacity(groups.len() + 1);
    for (g, grp) in groups.iter().enumerate() {
        group_at.push(written.len());
        let mut ps: Vec<u8> = grp.notes.iter().map(|&e| expected[e].pitch).collect();
        ps.sort();
        written.extend(ps.into_iter().map(|p| (p, g)));
    }
    group_at.push(written.len());
    let pitches: Vec<u8> = written.iter().map(|w| w.0).collect();
    let group_of = |k: usize| written.get(k).map_or(groups.len(), |w| w.1);

    let mut out = Vec::new();
    let (mut rows_a, mut rows_b) = (Vec::new(), Vec::new());
    let mut i = 0;
    while i < extras.len() {
        let mut j = i + 1;
        while j < extras.len() && extras[j].played == extras[j - 1].played + 1 {
            j += 1;
        }
        if j - i < need {
            i = j;
            continue;
        }
        // Chord clusters in time, low to high; `splits` holds where each
        // cluster begins in `seq`, and its first played note.
        let mut seq: Vec<u8> = Vec::new();
        let mut splits: Vec<(usize, usize)> = Vec::new();
        let mut k = i;
        while k < j {
            let start = played[extras[k].played].on_us;
            splits.push((seq.len(), extras[k].played));
            let mut l = k;
            let mut cluster = Vec::new();
            while l < j
                && played[extras[l].played].on_us - start <= (th.chord_spread_ms * 1000.0) as u64
            {
                cluster.push(extras[l].pitch);
                l += 1;
            }
            cluster.sort();
            seq.extend(cluster);
            k = l;
        }
        let (first_p, last_p) = (extras[i].played, extras[j - 1].played);
        let before = (0..first_p).rev().find_map(|p| played_group[p]);
        let after = (last_p + 1..played.len()).find_map(|p| played_group[p]);
        let run_start = played[first_p].on_us;
        let next_on = played.get(last_p + 1).map(|n| n.on_us);
        let tol = seq.len() / 4;

        // The abandoned attempt, then the replay: split the run between two
        // clusters (or at either end) and match each side.
        splits.push((seq.len(), last_p + 1));
        // How long the player paused before the note at `q`.
        let pause = |q: usize| match (q.checked_sub(1).map(|r| &played[r]), played.get(q)) {
            (Some(a), Some(b)) => b.on_us - a.on_us,
            _ => 0,
        };
        // Where the replay can end: at the aligned note after the run, or
        // anywhere if none follows (latest first, nearest the run).
        let ends: Vec<usize> = match after {
            Some(g) => vec![group_at[g]],
            None if seq.len() <= RESTART_FREE_END_MAX_NOTES => {
                group_at.iter().rev().copied().collect()
            }
            None => vec![],
        };
        let mut found: Option<(usize, u64)> = None;
        if !ends.is_empty() {
            let a0 = before.map_or(0, |g| group_at[g + 1]);
            let a_target = &pitches[a0..(a0 + seq.len() + tol).min(pitches.len())];
            prefix_edits(&seq, a_target, &mut rows_a);
            let rev_seq: Vec<u8> = seq.iter().rev().copied().collect();
            // (edits, pause before the replay, group it starts from, when)
            let mut best: Option<(usize, u64, usize, u64)> = None;
            for e in ends {
                let rev_target: Vec<u8> = pitches[e.saturating_sub(seq.len() + tol)..e]
                    .iter()
                    .rev()
                    .copied()
                    .collect();
                prefix_edits(&rev_seq, &rev_target, &mut rows_b);
                for &(s, q) in &splits {
                    let (ca, ta) = rows_a[s];
                    let (cb, tb) = rows_b[seq.len() - s];
                    // Where the abandoned attempt would have gone on.
                    let carried_on = group_of(a0 + ta);
                    let to = match (s == seq.len(), after) {
                        (true, Some(after)) => after,
                        // Nothing replayed and nothing after: no restart.
                        (true, None) => continue,
                        (false, Some(after)) => group_of(e - tb).min(after),
                        (false, None) => {
                            let g = group_of(e - tb);
                            let downbeat = g == 0
                                || groups
                                    .get(g)
                                    .is_some_and(|grp| expected[grp.notes[0]].position.beat == 1.0);
                            if seq.len() - s < need || !downbeat {
                                continue;
                            }
                            g
                        }
                    };
                    let (cost, paused) = (ca + cb, pause(q));
                    if cost <= tol
                        && to < carried_on
                        && best.is_none_or(|b| cost < b.0 || (cost == b.0 && paused > b.1))
                    {
                        let at = played.get(q).map_or(run_start, |n| n.on_us);
                        best = Some((cost, paused, to, at));
                    }
                }
            }
            found = best.map(|b| (b.2, b.3));
        }
        if found.is_none() {
            // Repeated material matches in several places (one per pass).
            // Take the match nearest the aligned notes around the run: the
            // next one played after it, else the last one before it.
            let prefix = &seq[..need];
            let anchor = after.or(before);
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
            found = best.map(|w| {
                // The jump back happens where the played order goes backwards
                // in the score: at the start of the run if the run is the
                // repeat, or right after it if the run was the abandoned
                // first attempt.
                let g = written[w].1;
                let first_attempt = times[g].is_some_and(|t| t > run_start as f64 / 1000.0);
                let at = match (first_attempt, next_on) {
                    (true, Some(next)) => next,
                    _ => run_start,
                };
                (g, at)
            });
        }
        if let Some((g, at)) = found {
            for x in extras[i..j].iter_mut() {
                x.in_restart = true;
            }
            out.push((
                g,
                at as f64 / 1000.0,
                j - i,
                run_start as f64 / 1000.0,
                played[last_p].on_us as f64 / 1000.0,
            ));
        }
        i = j;
    }
    out
}

fn rate(take: &RawTake, m: &Metrics, tempo_applies: bool, th: &Thresholds) -> Outcome {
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

#[cfg(test)]
mod tests {
    use super::*;
    use score::{NoteId, Q};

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
