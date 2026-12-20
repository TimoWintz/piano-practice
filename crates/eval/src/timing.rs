//! When each onset was played, and what the gaps between them say: where
//! the player hesitated or stopped against their own local tempo, how
//! evenly they played between those, and how fast.

use crate::align::{mean_onset_ms, Group};
use crate::metrics::{median, r3};
use crate::{Finding, NoteAlignment, Thresholds};
use midi_io::PlayedNote;
use score::{ExpectedNote, Position};

/// The gap between two consecutive onsets the take reached.
pub(crate) struct Gap {
    /// When the onset before it was played.
    pub from_ms: f64,
    /// The group after it.
    pub to: usize,
    /// How long it is written, in quarter notes.
    pub exp_q: f64,
    /// How long it took.
    pub act_ms: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum GapKind {
    Even,
    Hesitation,
    Stop,
}

/// The gaps between the onsets a take reached, each classified against the
/// local tempo of its neighbours.
pub(crate) struct Gaps {
    pub gaps: Vec<Gap>,
    pub kinds: Vec<GapKind>,
    /// The quarter note (ms) each gap was measured against.
    pub q_ms_at: Vec<f64>,
    /// The player's quarter note over the whole take: the median gap's.
    pub global_q_ms: f64,
}

impl Gaps {
    /// Whether gap `i` is a hesitation or a stop.
    pub fn flagged(&self, i: usize) -> bool {
        self.kinds[i] != GapKind::Even
    }
}

/// The gaps between the `reached` groups, played at `times`, classified.
///
/// Each gap is measured against the local tempo of its neighbours, leaving
/// out neighbours that are themselves hesitations or stops: otherwise
/// pauses close together raise each other's reference and hide one
/// another. Which gaps those are depends on the references, so classify,
/// re-estimate without the gaps flagged, and repeat until nothing changes.
pub(crate) fn classify_gaps(
    groups: &[Group],
    times: &[Option<f64>],
    reached: &[usize],
    default_q_ms: f64,
    th: &Thresholds,
) -> Gaps {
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
    Gaps {
        gaps,
        kinds,
        q_ms_at,
        global_q_ms,
    }
}

/// The stops and hesitations among a take's gaps.
pub(crate) struct Pauses {
    pub findings: Vec<Finding>,
    /// The time each finding spans, in ms: from the first note of the chord
    /// before it to the last of the chord after it, not between their mean
    /// onsets. A run of extras always lies between two aligned notes, and
    /// with a rolled chord either can fall on the far side of its chord's
    /// mean.
    pub spans: Vec<(f64, f64)>,
    /// The time they took beyond what is written, in ms.
    pub excess_ms: f64,
}

/// The stops and hesitations among `gaps`, at the positions `group_pos`
/// gives.
pub(crate) fn pauses(
    gaps: &Gaps,
    reached: &[usize],
    spans: &[Option<(f64, f64)>],
    group_pos: impl Fn(usize) -> Position,
) -> Pauses {
    let mut out = Pauses {
        findings: Vec::new(),
        spans: Vec::new(),
        excess_ms: 0.0,
    };
    for (i, gap) in gaps.gaps.iter().enumerate() {
        let q_ms = gaps.q_ms_at[i];
        let expected_ms = gap.exp_q * q_ms;
        let excess = gap.act_ms - expected_ms;
        let position = group_pos(gap.to);
        let from = reached[i];
        let start = spans[from].map_or(gap.from_ms, |s| s.0.min(gap.from_ms));
        let end = spans[gap.to].map_or(gap.from_ms + gap.act_ms, |s| {
            s.1.max(gap.from_ms + gap.act_ms)
        });
        out.findings.push(match gaps.kinds[i] {
            GapKind::Even => continue,
            GapKind::Stop => Finding::Stop {
                position,
                gap_ms: Some(r3(gap.act_ms)),
            },
            GapKind::Hesitation => Finding::Hesitation {
                position,
                gap_ms: r3(gap.act_ms),
                expected_ms: r3(expected_ms),
                excess_ms: r3(excess),
                excess_quarters: r3(excess / q_ms),
            },
        });
        out.spans.push((start, end));
        out.excess_ms += excess;
    }
    out
}

/// How far each onset fell from the local tempo, within the stretches
/// between flagged gaps.
pub(crate) struct Residuals {
    /// Per group: the residual in ms.
    pub ms: Vec<Option<f64>>,
    /// Per group: the residual in quarter notes, and the local tempo (bpm).
    pub local: Vec<(Option<f64>, Option<f64>)>,
    /// Per group: it starts a stretch after a flagged gap.
    pub run_start: Vec<bool>,
    /// The root mean square of the residuals, in quarter notes.
    pub rms_quarters: Option<f64>,
    /// The largest residual (in quarter notes) and its group.
    pub max: Option<(usize, f64)>,
}

/// Timing residuals around the local tempo: each onset against a line
/// fitted to its neighbours within its stretch between flagged gaps.
pub(crate) fn residuals(
    groups: &[Group],
    times: &[Option<f64>],
    reached: &[usize],
    gaps: &Gaps,
    th: &Thresholds,
) -> Residuals {
    let mut residual = vec![None; groups.len()];
    let mut local = vec![(None, None); groups.len()];
    let mut residual_q: Vec<(usize, f64)> = Vec::new();
    let mut runs: Vec<Vec<usize>> = vec![];
    if !reached.is_empty() {
        runs.push(vec![reached[0]]);
        for (i, gap) in gaps.gaps.iter().enumerate() {
            if gaps.flagged(i) {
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
    let rms_quarters = (!residual_q.is_empty()).then(|| {
        r3((residual_q.iter().map(|(_, r)| r * r).sum::<f64>() / residual_q.len() as f64).sqrt())
    });
    let max = residual_q
        .iter()
        .copied()
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
    Residuals {
        ms: residual,
        local,
        run_start,
        rms_quarters,
        max,
    }
}

/// The playing tempo (pauses taken out: `excess_ms`) and the effective
/// tempo (pauses left in), in bpm, from the first onset reached to the
/// last; none for a take that reached fewer than two.
pub(crate) fn tempo(
    groups: &[Group],
    times: &[Option<f64>],
    reached: &[usize],
    excess_ms: f64,
) -> (Option<f64>, Option<f64>) {
    match (reached.first(), reached.last()) {
        (Some(&a), Some(&b)) if b != a => {
            let q = groups[b].onset_q - groups[a].onset_q;
            let ms = times[b].unwrap() - times[a].unwrap();
            let playing = ms - excess_ms;
            (
                (playing > 0.0).then(|| r3(60000.0 * q / playing)),
                (ms > 0.0).then(|| r3(60000.0 * q / ms)),
            )
        }
        _ => (None, None),
    }
}

/// Mean onset (ms) of the played notes aligned to each group: right pitches
/// first, then wrong ones.
pub(crate) fn group_times(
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
pub(crate) fn group_spans(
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
