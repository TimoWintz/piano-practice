//! What a score says about its piece: its bars, time signatures and the
//! tags read from it.
//!
//! The build script includes this file too, to work the facts out once for
//! every repertoire score (see `build.rs`), so it uses only `score` and the
//! standard library.

use score::{Hand, Score};
use std::collections::HashSet;

/// The facts read from a score, before the piece's own tags are added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScoreFacts {
    /// Written bars, a pickup included.
    pub bars: usize,
    /// Time signatures in order of appearance: `2/4`, or `3/4, 4/4`.
    pub time: String,
    /// The tags read from the score, in this order: `chords`, `staccato`,
    /// `repeats`, `pickup`.
    pub derived: Vec<&'static str>,
}

/// The tags [`score_facts`] can read, in the order it lists them.
pub const DERIVED: [&str; 4] = ["chords", "staccato", "repeats", "pickup"];

pub fn score_facts(score: &Score) -> ScoreFacts {
    let mut times: Vec<String> = Vec::new();
    for m in &score.measures {
        let t = format!("{}/{}", m.time.beats, m.time.beat_type);
        if times.last() != Some(&t) && !times.contains(&t) {
            times.push(t);
        }
    }
    let found = derived_tags(score);
    ScoreFacts {
        bars: score.measures.len(),
        time: times.join(", "),
        derived: DERIVED.into_iter().filter(|t| found.contains(t)).collect(),
    }
}

fn derived_tags(score: &Score) -> HashSet<&'static str> {
    let mut out = HashSet::new();
    let mut onsets = HashSet::new();
    for n in score.played_notes() {
        if score.continues_tie(n.id) {
            continue;
        }
        let hand = matches!(n.hand, Hand::Right);
        if !onsets.insert((hand, n.measure, n.offset)) {
            out.insert("chords");
        }
        if n.staccato {
            out.insert("staccato");
        }
    }
    if score.unfolded.len() > score.measures.len() {
        out.insert("repeats");
    }
    if let Some(first) = score.measures.first() {
        if first.implicit && first.duration < first.time.measure_len() {
            out.insert("pickup");
        }
    }
    out
}
