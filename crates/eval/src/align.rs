//! Aligning a take to the written notes.
//!
//! [`Aligner`] is the seam between alignment and everything measured from it:
//! an aligner says which played note each written note was matched to, and
//! the metrics, findings and grade are computed from that alone. [`DpAligner`]
//! is the one for one voice per hand (Levels 1 to 3); a polyphonic aligner
//! for Level 4 and above plugs in behind the same trait.
//!
//! [`DpAligner`] aligns written onsets to played notes by dynamic
//! programming. The written notes are grouped by onset (a chord, or both
//! hands striking together). Played notes are in time order. Each group takes
//! a contiguous run of played notes whose spread fits a chord, so a slightly
//! spread chord is one group while two fast notes in succession stay two
//! attacks: pitch decides which group each note belongs to. Unassigned played
//! notes are extra. A second pass adds a timing cost from a tempo map fitted
//! to the first pass, smoothed so that one misplaced anchor does not bend it,
//! which settles ties between equally good pitch alignments.

use midi_io::PlayedNote;
use score::ExpectedNote;

/// Which played note each written note was matched to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NoteAlignment {
    /// Per expected note (same order and length as the expected notes), the
    /// played note matched to it, whether its pitch is right or not. `None`
    /// is a note left out.
    pub matched: Vec<Option<usize>>,
    /// Played notes matched to no written note.
    pub extras: Vec<ExtraNote>,
}

/// A played note matched to no written note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExtraNote {
    /// Index into the played notes.
    pub played: usize,
    /// The expected note the aligner placed it beside, if it knows; otherwise
    /// the evaluator reports it at the nearest onset in time.
    pub near: Option<usize>,
}

/// Aligns a take to the written notes.
pub trait Aligner {
    /// `expected` is in onset order; `played` in time order.
    /// `default_q_ms` is the target tempo's quarter in milliseconds, for an
    /// aligner that needs a tempo before it has seen the take's own.
    fn align(
        &self,
        expected: &[ExpectedNote],
        played: &[PlayedNote],
        default_q_ms: f64,
    ) -> NoteAlignment;
}

/// The dynamic-programming aligner for one voice per hand: each written onset
/// takes a contiguous run of played notes no wider than a chord's spread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DpAligner {
    /// Notes of one written chord may arrive this far apart (ms).
    pub chord_spread_ms: f64,
}

/// Quarters on each side of an anchor that smooth the second pass's tempo map.
const TEMPO_WINDOW_Q: f64 = 3.0;

impl Aligner for DpAligner {
    fn align(
        &self,
        expected: &[ExpectedNote],
        played: &[PlayedNote],
        default_q_ms: f64,
    ) -> NoteAlignment {
        let groups = groups(expected);
        // Pass 1: pitch only. Pass 2: with a tempo map fitted to pass 1.
        let (path, first) = align(expected, &groups, played, self.chord_spread_ms, None, None);
        let anchors = first.groups.iter().enumerate().filter_map(|(g, gm)| {
            mean_onset_ms(played, gm.correct.iter().map(|x| x.1)).map(|t| (groups[g].onset_q, t))
        });
        let map = TempoMap::smoothed(anchors.collect(), default_q_ms, TEMPO_WINDOW_Q);
        // The first pass's path, costed with the map, bounds the second.
        let (_, res) = align(
            expected,
            &groups,
            played,
            self.chord_spread_ms,
            Some(&map),
            Some(&path),
        );

        let mut out = NoteAlignment {
            matched: vec![None; expected.len()],
            extras: Vec::new(),
        };
        for (g, gm) in res.groups.iter().enumerate() {
            for &(e, p) in gm.correct.iter().chain(gm.wrong.iter()) {
                out.matched[e] = Some(p);
            }
            out.extras.extend(gm.extra.iter().map(|&p| ExtraNote {
                played: p,
                near: Some(groups[g].notes[0]),
            }));
        }
        out.extras.extend(res.skipped.iter().map(|&p| ExtraNote {
            played: p,
            near: None,
        }));
        out.extras.sort_by_key(|x| x.played);
        out
    }
}

/// Mean onset (ms) of the given played notes.
pub(crate) fn mean_onset_ms(played: &[PlayedNote], ps: impl Iterator<Item = usize>) -> Option<f64> {
    let (mut sum, mut n) = (0.0, 0usize);
    for p in ps {
        sum += played[p].on_us as f64 / 1000.0;
        n += 1;
    }
    (n > 0).then(|| sum / n as f64)
}

pub(crate) struct Group {
    pub onset_q: f64,
    /// Indices into the expected notes, ascending.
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
struct GroupMatch {
    /// (expected, played)
    correct: Vec<(usize, usize)>,
    wrong: Vec<(usize, usize)>,
    extra: Vec<usize>,
}

struct AlignResult {
    groups: Vec<GroupMatch>,
    /// Played notes outside every group's run.
    skipped: Vec<usize>,
}

/// Piecewise-linear map from score time (quarters) to take time (ms).
struct TempoMap {
    pts: Vec<(f64, f64)>,
    default_q_ms: f64,
}

impl TempoMap {
    fn new(mut pts: Vec<(f64, f64)>, default_q_ms: f64) -> Self {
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
    fn smoothed(pts: Vec<(f64, f64)>, default_q_ms: f64, window_q: f64) -> Self {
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
    fn q_ms(&self, q: f64) -> f64 {
        match self.segment(q) {
            Some((a, b)) => ((b.1 - a.1) / (b.0 - a.0)).max(1.0),
            None => self.default_q_ms,
        }
    }

    fn predict(&self, q: f64) -> Option<f64> {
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

/// Buffers reused by every [`match_group`] call, so the DP's inner loop does
/// not allocate.
#[derive(Default)]
struct Scratch {
    /// Per note of the run: already matched.
    used: Vec<bool>,
    /// Expected notes without an exact pitch match.
    unmatched: Vec<usize>,
    /// (semitones apart, index into `unmatched`, offset in the run).
    pairs: Vec<(u8, usize, usize)>,
    /// Per entry of `unmatched`: paired as a substitution.
    paired: Vec<bool>,
}

/// Match one group to a run of played notes by pitch. Returns the cost and
/// how many written notes got a played note. The DP only needs those; the
/// backtrack passes `out` to get the match itself.
fn match_group(
    expected: &[ExpectedNote],
    group: &Group,
    played: &[PlayedNote],
    run: std::ops::Range<usize>,
    s: &mut Scratch,
    mut out: Option<&mut GroupMatch>,
) -> (f64, usize) {
    let run_notes = &played[run.clone()];
    s.used.clear();
    s.used.resize(run_notes.len(), false);
    s.unmatched.clear();
    let mut assigned = 0;
    // Exact pitch matches; earliest played note first.
    for &e in &group.notes {
        let pitch = expected[e].pitch;
        match (0..run_notes.len()).find(|&k| !s.used[k] && run_notes[k].pitch == pitch) {
            Some(k) => {
                s.used[k] = true;
                assigned += 1;
                if let Some(m) = out.as_deref_mut() {
                    m.correct.push((e, run.start + k));
                }
            }
            None => s.unmatched.push(e),
        }
    }
    let mut cost = 0.0;
    if !s.unmatched.is_empty() {
        // Pair the rest as substitutions, nearest pitches first.
        s.pairs.clear();
        for (u, &e) in s.unmatched.iter().enumerate() {
            for (k, n) in run_notes.iter().enumerate() {
                if !s.used[k] {
                    let d = (expected[e].pitch as i16 - n.pitch as i16).unsigned_abs() as u8;
                    s.pairs.push((d, u, k));
                }
            }
        }
        s.pairs.sort_unstable();
        s.paired.clear();
        s.paired.resize(s.unmatched.len(), false);
        for &(d, u, k) in &s.pairs {
            if s.used[k] || s.paired[u] {
                continue;
            }
            s.used[k] = true;
            s.paired[u] = true;
            assigned += 1;
            if let Some(m) = out.as_deref_mut() {
                m.wrong.push((s.unmatched[u], run.start + k));
            }
            cost += C_WRONG + C_WRONG_PER_SEMITONE * (d.min(12) as f64);
        }
        for &paired in &s.paired {
            if !paired {
                cost += C_MISS;
            }
        }
    }
    for (k, &used) in s.used.iter().enumerate() {
        if !used {
            if let Some(m) = out.as_deref_mut() {
                m.extra.push(run.start + k);
            }
            cost += C_EXTRA;
        }
    }
    if let Some(m) = out {
        m.correct.sort_unstable();
        m.wrong.sort_unstable();
    }
    (cost, assigned)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Start,
    /// The played note is extra.
    Extra,
    /// The group takes this many played notes.
    Group(u8),
}

/// The DP's cost model: what each step costs, with or without a tempo map.
struct Costs<'a> {
    expected: &'a [ExpectedNote],
    groups: &'a [Group],
    played: &'a [PlayedNote],
    /// Per group, where the tempo map expects it and its local quarter (ms).
    timing: Vec<Option<(f64, f64)>>,
    /// Written notes in groups `g..`, per `g` (one more entry than groups).
    notes_left: Vec<usize>,
}

impl<'a> Costs<'a> {
    fn new(
        expected: &'a [ExpectedNote],
        groups: &'a [Group],
        played: &'a [PlayedNote],
        tempo: Option<&TempoMap>,
    ) -> Self {
        let timing = groups
            .iter()
            .map(|grp| {
                let map = tempo?;
                map.predict(grp.onset_q)
                    .map(|pred| (pred, map.q_ms(grp.onset_q)))
            })
            .collect();
        let mut notes_left = vec![0usize; groups.len() + 1];
        for g in (0..groups.len()).rev() {
            notes_left[g] = notes_left[g + 1] + groups[g].notes.len();
        }
        Costs {
            expected,
            groups,
            played,
            timing,
            notes_left,
        }
    }

    /// A lower bound on the cost of finishing from cell `(g, p)`: each played
    /// note left over is at least an extra (1), each written note at least a
    /// miss (0.75, at the tail).
    fn rest(&self, g: usize, p: usize) -> f64 {
        let d = (self.played.len() - p) as f64 - self.notes_left[g] as f64;
        if d > 0.0 {
            d * C_EXTRA
        } else {
            -d * C_MISS_TAIL
        }
    }

    /// Cost of group `g` taking the `k` played notes from `p`, given the sum
    /// of their onsets in ms (summed in order).
    fn group(&self, g: usize, p: usize, k: usize, sum_ms: f64, s: &mut Scratch) -> f64 {
        let grp = &self.groups[g];
        let (mut gc, assigned) = match_group(self.expected, grp, self.played, p..p + k, s, None);
        if k == 0 && p == self.played.len() {
            gc = grp.notes.len() as f64 * C_MISS_TAIL;
        }
        if let (Some((pred, q_ms)), true) = (self.timing[g], k > 0 && assigned > 0) {
            let dev_q = (sum_ms / k as f64 - pred).abs() / q_ms;
            gc += C_TIME_PER_QUARTER * dev_q.min(TIME_CAP_QUARTERS);
        }
        gc
    }

    /// Total cost of a path, step by step as the DP adds it up.
    fn path(&self, steps: &[Step], s: &mut Scratch) -> f64 {
        let (mut c, mut g, mut p) = (0.0, 0, 0);
        for &step in steps {
            match step {
                Step::Extra => {
                    c += C_EXTRA;
                    p += 1;
                }
                Step::Group(k) => {
                    let k = k as usize;
                    let sum_ms =
                        (p..p + k).fold(0.0, |a, i| a + self.played[i].on_us as f64 / 1000.0);
                    c += self.group(g, p, k, sum_ms, s);
                    g += 1;
                    p += k;
                }
                Step::Start => {}
            }
        }
        c
    }
}

/// Slack on the pruning bound, far above rounding error and far below any
/// real cost difference.
const PRUNE_EPS: f64 = 1e-6;

/// The best path through the DP, if its cost is at most `bound`.
///
/// Every cell `(g, p)` (`g` groups done, `p` played notes used) whose cost so
/// far plus [`Costs::rest`] exceeds `bound` is not expanded. That lower
/// bound never overestimates and drops by no more than the cost of any step,
/// so a cell on a path costing at most `bound` is never pruned, and a pruned
/// cell cannot tie with one on the best path. The best path and how ties
/// between equal paths are broken are those of the full table.
///
/// `tables` holds the cost and back-pointer tables, reused between calls.
fn solve(
    costs: &Costs,
    chord_spread_ms: f64,
    bound: f64,
    s: &mut Scratch,
    tables: &mut (Vec<f64>, Vec<Step>),
) -> Option<(f64, Vec<Step>)> {
    let (groups, played) = (costs.groups, costs.played);
    let n = groups.len();
    let m = played.len();
    let w = m + 1;
    let rest = |g: usize, p: usize| costs.rest(g, p);
    let (cost, back) = tables;
    cost.clear();
    cost.resize((n + 1) * w, f64::INFINITY);
    back.clear();
    back.resize((n + 1) * w, Step::Start);
    cost[0] = 0.0;
    let spread_us = (chord_spread_ms * 1000.0) as u64;
    for g in 0..=n {
        for p in 0..=m {
            let c = cost[g * w + p];
            if !c.is_finite() || c + rest(g, p) > bound + PRUNE_EPS {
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
                // Sum of the run's onsets in ms, grown with k.
                let mut sum_ms = 0.0;
                for k in 0..=max_k {
                    if k >= 1 {
                        sum_ms += played[p + k - 1].on_us as f64 / 1000.0;
                    }
                    if k >= 2 && played[p + k - 1].on_us - played[p].on_us > spread_us {
                        break;
                    }
                    let nc = c + costs.group(g, p, k, sum_ms, s);
                    let idx = (g + 1) * w + p + k;
                    if nc < cost[idx] {
                        cost[idx] = nc;
                        back[idx] = Step::Group(k as u8);
                    }
                }
            }
        }
    }
    let total = cost[n * w + m];
    if total > bound + PRUNE_EPS {
        return None;
    }
    let mut steps = Vec::new();
    let (mut g, mut p) = (n, m);
    while g > 0 || p > 0 {
        let step = back[g * w + p];
        match step {
            Step::Extra => p -= 1,
            Step::Group(k) => {
                g -= 1;
                p -= k as usize;
            }
            Step::Start => unreachable!("alignment backtrack reached an unset cell"),
        }
        steps.push(step);
    }
    steps.reverse();
    Some((total, steps))
}

/// Align with the given tempo map (or by pitch alone). `known` is a path to
/// beat: its cost bounds the search. Without one, the bound starts low (but
/// never below what the note counts alone cost) and doubles until a path
/// fits under it.
fn align(
    expected: &[ExpectedNote],
    groups: &[Group],
    played: &[PlayedNote],
    chord_spread_ms: f64,
    tempo: Option<&TempoMap>,
    known: Option<&[Step]>,
) -> (Vec<Step>, AlignResult) {
    let costs = Costs::new(expected, groups, played, tempo);
    let mut s = Scratch::default();
    let mut bound = match known {
        Some(path) => costs.path(path, &mut s),
        None => (4.0 + 0.02 * (expected.len() + played.len()) as f64).max(costs.rest(0, 0)),
    };
    let mut tables = (Vec::new(), Vec::new());
    let steps = loop {
        if let Some((_, steps)) = solve(&costs, chord_spread_ms, bound, &mut s, &mut tables) {
            break steps;
        }
        bound = if bound < 1e6 {
            bound * 2.0
        } else {
            f64::INFINITY
        };
    };
    // Only now build each group's match.
    let mut result_groups = vec![GroupMatch::default(); groups.len()];
    let mut skipped = Vec::new();
    let (mut g, mut p) = (0, 0);
    for &step in &steps {
        match step {
            Step::Extra => {
                skipped.push(p);
                p += 1;
            }
            Step::Group(k) => {
                let k = k as usize;
                match_group(
                    expected,
                    &groups[g],
                    played,
                    p..p + k,
                    &mut s,
                    Some(&mut result_groups[g]),
                );
                g += 1;
                p += k;
            }
            Step::Start => {}
        }
    }
    (
        steps,
        AlignResult {
            groups: result_groups,
            skipped,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use score::{Hand, NoteId, OccurrenceId, Position, Q};

    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self, n: u64) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 33) % n
        }
    }

    fn note(i: usize, pitch: u8, onset: Q) -> ExpectedNote {
        ExpectedNote {
            occurrence: OccurrenceId {
                note: NoteId(i as u32),
                pass: 1,
            },
            pitch,
            hand: if pitch >= 60 { Hand::Right } else { Hand::Left },
            onset,
            duration: Q::new(1, 2),
            staccato: false,
            measure: 0,
            position: Position {
                bar: "1".into(),
                beat: 1.0,
                pass: 1,
                repeated: false,
                unfolded_measure: 0,
            },
        }
    }

    /// A random melody with chords, and a take of it with slips, garbage
    /// runs, jumps back and timing noise.
    fn case(rng: &mut Lcg, len: usize, mess: u64) -> (Vec<ExpectedNote>, Vec<PlayedNote>) {
        let mut expected = Vec::new();
        for g in 0..len {
            let onset = Q::new(g as i64, 2);
            let size = 1 + (rng.next(10) / 7) as usize;
            let mut pitches: Vec<u8> = (0..size).map(|_| 55 + rng.next(12) as u8).collect();
            pitches.sort();
            pitches.dedup();
            for p in pitches {
                expected.push(note(expected.len(), p, onset));
            }
        }
        let mut played = Vec::new();
        let mut t = 500_000u64;
        let mut e = 0;
        while e < expected.len() {
            let r = rng.next(100);
            let pitch = expected[e].pitch;
            if r < mess {
                // Wrong pitch.
                played.push((t, pitch + 1 + rng.next(3) as u8));
            } else if r < 2 * mess {
                // Left out.
            } else if r < 3 * mess {
                // A burst of garbage.
                for _ in 0..rng.next(6) {
                    played.push((t, 50 + rng.next(20) as u8));
                    t += 60_000;
                }
                played.push((t, pitch));
            } else if r < 3 * mess + 2 && e > 6 {
                // Jump back a few notes.
                e -= 1 + rng.next(5) as usize;
                t += 400_000;
                continue;
            } else {
                played.push((t, pitch));
            }
            let next_onset = expected.get(e + 1).map(|n| n.onset);
            if next_onset != Some(expected[e].onset) {
                t += 250_000 + rng.next(80_000);
            } else {
                t += rng.next(30_000);
            }
            e += 1;
        }
        played.sort();
        let played = played
            .into_iter()
            .map(|(on_us, pitch)| PlayedNote {
                pitch,
                velocity: 64,
                channel: 0,
                on_us,
                off_us: Some(on_us + 200_000),
            })
            .collect();
        (expected, played)
    }

    #[test]
    fn pruned_search_finds_the_full_tables_path() {
        let mut rng = Lcg(7);
        for round in 0..300 {
            let (expected, played) = case(&mut rng, 5 + round % 60, (round % 12) as u64);
            let groups = groups(&expected);
            let first = Costs::new(&expected, &groups, &played, None);
            let mut s = Scratch::default();
            let full = solve(
                &first,
                120.0,
                f64::INFINITY,
                &mut s,
                &mut (Vec::new(), Vec::new()),
            )
            .unwrap();
            let (path, _) = align(&expected, &groups, &played, 120.0, None, None);
            assert_eq!(path, full.1, "pitch pass, round {round}");

            let anchors = (0..groups.len())
                .map(|g| (groups[g].onset_q, 500.0 + 300.0 * groups[g].onset_q * 2.0))
                .collect();
            let map = TempoMap::smoothed(anchors, 600.0, TEMPO_WINDOW_Q);
            let second = Costs::new(&expected, &groups, &played, Some(&map));
            let full = solve(
                &second,
                120.0,
                f64::INFINITY,
                &mut s,
                &mut (Vec::new(), Vec::new()),
            )
            .unwrap();
            let (pruned, _) = align(&expected, &groups, &played, 120.0, Some(&map), Some(&path));
            assert_eq!(pruned, full.1, "timed pass, round {round}");
        }
    }
}
