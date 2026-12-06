//! Dynamic-programming alignment of written onsets to played notes.
//!
//! The written notes are grouped by onset (a chord, or both hands striking
//! together). Played notes are in time order. Each group takes a contiguous
//! run of played notes whose spread fits a chord, so a slightly spread chord
//! is one group while two fast notes in succession stay two attacks: pitch
//! decides which group each note belongs to. Unassigned played notes are
//! extra. A second pass adds a timing cost from a tempo map fitted to the
//! first pass, smoothed so that one misplaced anchor does not bend it, which
//! settles ties between equally good pitch alignments.

use midi_io::PlayedNote;
use score::ExpectedNote;

pub(crate) struct Group {
    pub onset_q: f64,
    /// Indices into the expected notes.
    pub notes: Vec<usize>,
}

pub(crate) fn groups(expected: &[ExpectedNote]) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    let mut last = None;
    for (i, n) in expected.iter().enumerate() {
        if last == Some(n.onset) {
            out.last_mut().unwrap().notes.push(i);
        } else {
            out.push(Group {
                onset_q: score::q_to_f64(n.onset),
                notes: vec![i],
            });
            last = Some(n.onset);
        }
    }
    out
}

#[derive(Clone, Debug, Default)]
pub(crate) struct GroupMatch {
    /// (expected, played)
    pub correct: Vec<(usize, usize)>,
    pub wrong: Vec<(usize, usize)>,
    pub missed: Vec<usize>,
    pub extra: Vec<usize>,
}

pub(crate) struct AlignResult {
    pub groups: Vec<GroupMatch>,
    /// Played notes outside every group's run.
    pub skipped: Vec<usize>,
}

/// Piecewise-linear map from score time (quarters) to take time (ms).
pub(crate) struct TempoMap {
    pts: Vec<(f64, f64)>,
    default_q_ms: f64,
}

impl TempoMap {
    pub fn new(mut pts: Vec<(f64, f64)>, default_q_ms: f64) -> Self {
        pts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut mono: Vec<(f64, f64)> = Vec::new();
        for p in pts {
            if mono.last().is_none_or(|l| p.0 > l.0 && p.1 > l.1) {
                mono.push(p);
            }
        }
        TempoMap {
            pts: mono,
            default_q_ms,
        }
    }

    /// A map through the anchors smoothed by a least-squares line over the
    /// anchors within `window_q` quarters of each. One anchor put on the
    /// wrong note (a missing note among repeated pitches, say) then bends
    /// the map only a little, so the timing cost can still tell the right
    /// alignment from the wrong one.
    pub fn smoothed(pts: Vec<(f64, f64)>, default_q_ms: f64, window_q: f64) -> Self {
        let fitted = pts
            .iter()
            .map(|&(q, t)| {
                let near: Vec<&(f64, f64)> =
                    pts.iter().filter(|p| (p.0 - q).abs() <= window_q).collect();
                if near.len() < 3 {
                    return (q, t);
                }
                let n = near.len() as f64;
                let mq = near.iter().map(|p| p.0).sum::<f64>() / n;
                let mt = near.iter().map(|p| p.1).sum::<f64>() / n;
                let sqq: f64 = near.iter().map(|p| (p.0 - mq).powi(2)).sum();
                if sqq <= 0.0 {
                    return (q, t);
                }
                let sqt: f64 = near.iter().map(|p| (p.0 - mq) * (p.1 - mt)).sum();
                (q, mt + sqt / sqq * (q - mq))
            })
            .collect();
        TempoMap::new(fitted, default_q_ms)
    }

    fn segment(&self, q: f64) -> Option<((f64, f64), (f64, f64))> {
        if self.pts.len() < 2 {
            return None;
        }
        let i = self
            .pts
            .partition_point(|p| p.0 <= q)
            .clamp(1, self.pts.len() - 1);
        Some((self.pts[i - 1], self.pts[i]))
    }

    /// Milliseconds per quarter around `q`.
    pub fn q_ms(&self, q: f64) -> f64 {
        match self.segment(q) {
            Some((a, b)) => ((b.1 - a.1) / (b.0 - a.0)).max(1.0),
            None => self.default_q_ms,
        }
    }

    pub fn predict(&self, q: f64) -> Option<f64> {
        match (self.pts.len(), self.segment(q)) {
            (0, _) => None,
            (1, _) => Some(self.pts[0].1 + (q - self.pts[0].0) * self.default_q_ms),
            (_, Some((a, _))) => Some(a.1 + (q - a.0) * self.q_ms(q)),
            _ => None,
        }
    }
}

const C_MISS: f64 = 1.0;
/// Missing a group after the last played note: the player stopped. Slightly
/// cheaper than missing one mid-take, so that when pitches repeat, a stop is
/// preferred over a gap in the middle.
const C_MISS_TAIL: f64 = 0.75;
const C_EXTRA: f64 = 1.0;
const C_WRONG: f64 = 1.0;
const C_WRONG_PER_SEMITONE: f64 = 0.01;
const C_TIME_PER_QUARTER: f64 = 0.5;
const TIME_CAP_QUARTERS: f64 = 3.0;

/// Match one group to a run of played notes by pitch.
pub(crate) fn match_group(
    expected: &[ExpectedNote],
    group: &Group,
    played: &[PlayedNote],
    run: std::ops::Range<usize>,
) -> (f64, GroupMatch) {
    let mut m = GroupMatch::default();
    let mut used = vec![false; run.len()];
    let mut unmatched_exp = Vec::new();
    // Exact pitch matches; earliest played note first.
    for &e in &group.notes {
        let pitch = expected[e].pitch;
        match (0..run.len()).find(|&k| !used[k] && played[run.start + k].pitch == pitch) {
            Some(k) => {
                used[k] = true;
                m.correct.push((e, run.start + k));
            }
            None => unmatched_exp.push(e),
        }
    }
    // Pair the rest as substitutions, nearest pitches first.
    let mut pairs: Vec<(u8, usize, usize)> = Vec::new();
    for &e in &unmatched_exp {
        for k in (0..run.len()).filter(|&k| !used[k]) {
            let d = (expected[e].pitch as i16 - played[run.start + k].pitch as i16).unsigned_abs()
                as u8;
            pairs.push((d, e, k));
        }
    }
    pairs.sort();
    let mut exp_done: Vec<usize> = Vec::new();
    let mut cost = 0.0;
    for (d, e, k) in pairs {
        if used[k] || exp_done.contains(&e) {
            continue;
        }
        used[k] = true;
        exp_done.push(e);
        m.wrong.push((e, run.start + k));
        cost += C_WRONG + C_WRONG_PER_SEMITONE * (d.min(12) as f64);
    }
    for e in unmatched_exp {
        if !exp_done.contains(&e) {
            m.missed.push(e);
            cost += C_MISS;
        }
    }
    for (k, _) in used.iter().enumerate().filter(|(_, u)| !**u) {
        m.extra.push(run.start + k);
        cost += C_EXTRA;
    }
    m.correct.sort();
    m.wrong.sort();
    m.missed.sort();
    (cost, m)
}

#[derive(Clone, Copy)]
enum Step {
    Start,
    Extra,
    Group(u8),
}

pub(crate) fn align(
    expected: &[ExpectedNote],
    groups: &[Group],
    played: &[PlayedNote],
    chord_spread_ms: f64,
    tempo: Option<&TempoMap>,
) -> AlignResult {
    let n = groups.len();
    let m = played.len();
    let w = m + 1;
    let mut cost = vec![f64::INFINITY; (n + 1) * w];
    let mut back = vec![Step::Start; (n + 1) * w];
    cost[0] = 0.0;
    let spread_us = (chord_spread_ms * 1000.0) as u64;
    for g in 0..=n {
        for p in 0..=m {
            let c = cost[g * w + p];
            if !c.is_finite() {
                continue;
            }
            if p < m {
                let nc = c + C_EXTRA;
                if nc < cost[g * w + p + 1] {
                    cost[g * w + p + 1] = nc;
                    back[g * w + p + 1] = Step::Extra;
                }
            }
            if g < n {
                let max_k = (groups[g].notes.len() + 2).min(m - p).min(u8::MAX as usize);
                for k in 0..=max_k {
                    if k >= 2 && played[p + k - 1].on_us - played[p].on_us > spread_us {
                        break;
                    }
                    let (mut gc, gm) = match_group(expected, &groups[g], played, p..p + k);
                    if k == 0 && p == m {
                        gc = groups[g].notes.len() as f64 * C_MISS_TAIL;
                    }
                    if let (Some(map), true) =
                        (tempo, k > 0 && (gm.correct.len() + gm.wrong.len()) > 0)
                    {
                        if let Some(pred) = map.predict(groups[g].onset_q) {
                            let mean = (p..p + k)
                                .map(|i| played[i].on_us as f64 / 1000.0)
                                .sum::<f64>()
                                / k as f64;
                            let dev_q = (mean - pred).abs() / map.q_ms(groups[g].onset_q);
                            gc += C_TIME_PER_QUARTER * dev_q.min(TIME_CAP_QUARTERS);
                        }
                    }
                    let nc = c + gc;
                    let idx = (g + 1) * w + p + k;
                    if nc < cost[idx] {
                        cost[idx] = nc;
                        back[idx] = Step::Group(k as u8);
                    }
                }
            }
        }
    }
    // Backtrack from (n, m).
    let mut result_groups = vec![GroupMatch::default(); n];
    let mut skipped = Vec::new();
    let (mut g, mut p) = (n, m);
    while g > 0 || p > 0 {
        match back[g * w + p] {
            Step::Extra => {
                p -= 1;
                skipped.push(p);
            }
            Step::Group(k) => {
                let k = k as usize;
                let (_, gm) = match_group(expected, &groups[g - 1], played, p - k..p);
                result_groups[g - 1] = gm;
                g -= 1;
                p -= k;
            }
            Step::Start => unreachable!("alignment backtrack reached an unset cell"),
        }
    }
    skipped.reverse();
    AlignResult {
        groups: result_groups,
        skipped,
    }
}
