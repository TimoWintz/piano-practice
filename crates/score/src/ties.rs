//! Following ties through the unfolded score.
//!
//! A tie is followed per visit, in playing order, so the same written note
//! can continue a tie on one pass of a repeat and be struck on another. A
//! continuation is matched to an open tie on the same pitch in the same part
//! that ends where it starts, preferring the same voice, then the same staff:
//! two voices holding one pitch keep their own ties, and a tie that crosses
//! to the other staff is still followed.

use crate::{OccurrenceId, Score, WrittenNote, Q};
use std::collections::HashMap;

/// One stroke of a key in a range of the unfolded score.
pub(crate) struct Attack<'a> {
    pub note: &'a WrittenNote,
    /// Unfolded measure index of the stroke.
    pub unfolded: usize,
    pub pass: u32,
    /// Onset in quarters from the start of the range.
    pub onset: Q,
    /// Sounding duration, including tied continuations inside the range.
    pub duration: Q,
    /// The visits that continue it.
    pub continuations: Vec<OccurrenceId>,
}

struct Open {
    attack: usize,
    end: Q,
    staff: u32,
    voice: String,
}

/// The strokes of unfolded measures `start..=end`, in playing order, with
/// ties followed inside the range only: a tie coming in from before `start`
/// is struck afresh, and one going on past `end` stops there.
pub(crate) fn attacks(score: &Score, start: usize, end: usize) -> Vec<Attack<'_>> {
    let mut by_measure: HashMap<usize, Vec<&WrittenNote>> = HashMap::new();
    for n in score.notes.iter().filter(|n| n.pitch.is_some()) {
        by_measure.entry(n.measure).or_default().push(n);
    }
    for v in by_measure.values_mut() {
        v.sort_by_key(|n| (n.offset, n.id));
    }
    let origin = score.unfolded_start.get(start).copied().unwrap_or_default();
    let mut out: Vec<Attack> = Vec::new();
    let mut open: HashMap<(usize, u8), Vec<Open>> = HashMap::new();
    for u in start..=end.min(score.unfolded.len().saturating_sub(1)) {
        let um = score.unfolded[u];
        let Some(notes) = by_measure.get(&um.measure) else {
            continue;
        };
        for &n in notes {
            let onset = score.unfolded_start[u] - origin + n.offset;
            let key = (n.part, n.pitch.unwrap());
            let chains = open.entry(key).or_default();
            // A tie that ended before this note can no longer continue.
            chains.retain(|c| c.end >= onset);
            let found = if n.tie_stop {
                let rank = |c: &Open| match (c.voice == n.voice, c.staff == n.staff) {
                    (true, true) => 0,
                    (true, false) => 1,
                    (false, true) => 2,
                    (false, false) => 3,
                };
                chains
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.end == onset)
                    .min_by_key(|(_, c)| rank(c))
                    .map(|(i, _)| i)
            } else {
                None
            };
            match found {
                Some(i) => {
                    let c = chains.remove(i);
                    let a = &mut out[c.attack];
                    a.duration += n.duration;
                    a.continuations.push(OccurrenceId {
                        note: n.id,
                        pass: um.pass,
                    });
                    if n.tie_start {
                        chains.push(Open {
                            attack: c.attack,
                            end: onset + n.duration,
                            staff: n.staff,
                            voice: n.voice.clone(),
                        });
                    }
                }
                None => {
                    if n.tie_start {
                        chains.push(Open {
                            attack: out.len(),
                            end: onset + n.duration,
                            staff: n.staff,
                            voice: n.voice.clone(),
                        });
                    }
                    out.push(Attack {
                        note: n,
                        unfolded: u,
                        pass: um.pass,
                        onset,
                        duration: n.duration,
                        continuations: Vec::new(),
                    });
                }
            }
        }
    }
    out
}
