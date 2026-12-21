//! Restarts: a run of extra notes that replays written material, the player
//! going back to try a passage again.

use crate::align::Group;
use crate::{AlignedExtra, AlignedNote, Thresholds};
use midi_io::PlayedNote;
use score::ExpectedNote;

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
pub(crate) fn detect_restarts(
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
