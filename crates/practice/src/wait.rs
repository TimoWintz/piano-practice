//! Wait mode: the score waits for the player, onset by onset, untimed.
//!
//! The segment's onsets (each a single note or a chord) are expected in
//! playing order, repeats unfolded and only the hands the segment asks
//! for. Once every key of the onset expected has been pressed, in any
//! order and however slowly, the next one is expected. A key that is not
//! of it is wrong: the player hears of it, but nothing fails or starts
//! again, and the same onset is still expected. The score reader leaves
//! grace notes out, so they are never expected; a key played for one of
//! the bar's grace notes is let pass, neither right nor wrong. Timing and
//! tempo play no
//! part, so a take in wait mode is never graded (see
//! [`crate::pipeline::evaluate_guided`]).

use crate::cue::Cue;
use score::NoteId;

/// The onset expected, as the window highlights it.
#[derive(Clone, Debug, PartialEq)]
pub struct Expected<'a> {
    /// 0-based, in playing order.
    pub index: usize,
    /// How many onsets the segment has.
    pub of: usize,
    /// The bar it is in: an index into the cue's bars.
    pub bar: usize,
    /// Its keys, and the written notes struck with them: `notes[i]` with
    /// `pitches[i]`.
    pub pitches: &'a [u8],
    pub notes: &'a [NoteId],
    /// Its keys pressed so far.
    pub heard: &'a [u8],
}

/// What a key pressed did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// A key of the onset expected, which still waits for others.
    Heard,
    /// The onset expected is complete: the next one is expected now.
    Advanced,
    /// The last onset is complete: the segment is played through.
    Completed,
    /// Not a key of the onset expected; it is still expected.
    Wrong,
    /// A grace note's key, written in the onset's bar: neither right nor
    /// wrong, and the onset is still expected.
    Grace,
    /// The segment was already played through: the key changes nothing.
    After,
}

#[derive(Clone, Debug)]
struct Onset {
    /// Its keys, as the cue lists them: distinct, since the score reader
    /// takes two voices striking one key for one note.
    pitches: Vec<u8>,
    notes: Vec<NoteId>,
    bar: usize,
    /// The keys of the grace notes written in its bar.
    graces: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct WaitFollower {
    onsets: Vec<Onset>,
    /// The onset expected; `onsets.len()` once played through.
    at: usize,
    /// Keys of it pressed so far.
    heard: Vec<u8>,
}

impl WaitFollower {
    pub fn new(cue: &Cue) -> Self {
        WaitFollower {
            onsets: cue
                .onsets
                .iter()
                .map(|o| {
                    let measure = cue.bars.get(o.bar).map(|b| b.measure);
                    Onset {
                        pitches: o.pitches.clone(),
                        notes: o.notes.clone(),
                        bar: o.bar,
                        graces: cue
                            .grace_notes
                            .iter()
                            .filter(|g| Some(g.measure) == measure)
                            .map(|g| g.pitch)
                            .collect(),
                    }
                })
                .collect(),
            at: 0,
            heard: Vec::new(),
        }
    }

    /// The onset expected now; `None` once the segment is played through
    /// (or if it has nothing to play).
    pub fn expected(&self) -> Option<Expected<'_>> {
        let o = self.onsets.get(self.at)?;
        Some(Expected {
            index: self.at,
            of: self.onsets.len(),
            bar: o.bar,
            pitches: &o.pitches,
            notes: &o.notes,
            heard: &self.heard,
        })
    }

    /// Whether every onset has been played.
    pub fn completed(&self) -> bool {
        self.at >= self.onsets.len()
    }

    /// How many onsets have been played.
    pub fn played(&self) -> usize {
        self.at
    }

    /// A key pressed. Releasing keys changes nothing, and neither does
    /// pressing again a key of the onset already heard.
    pub fn note_on(&mut self, pitch: u8) -> Step {
        let Some(o) = self.onsets.get(self.at) else {
            return Step::After;
        };
        if !o.pitches.contains(&pitch) {
            return if o.graces.contains(&pitch) {
                Step::Grace
            } else {
                Step::Wrong
            };
        }
        if !self.heard.contains(&pitch) {
            self.heard.push(pitch);
        }
        if o.pitches.iter().any(|p| !self.heard.contains(p)) {
            return Step::Heard;
        }
        self.at += 1;
        self.heard.clear();
        if self.completed() {
            Step::Completed
        } else {
            Step::Advanced
        }
    }
}

/// How many onsets playing these keys, in order, gets through in wait
/// mode (all of them: the segment was played through). How a saved
/// wait-mode take shows what it reached, whatever the evaluator's timed
/// alignment makes of its long waits.
pub fn played_through(cue: &Cue, keys: impl IntoIterator<Item = u8>) -> usize {
    let mut f = WaitFollower::new(cue);
    for k in keys {
        if f.note_on(k) == Step::Completed {
            break;
        }
    }
    f.played()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cue::cue;
    use crate::testutil::loaded;

    fn score(name: &str) -> String {
        std::fs::read_to_string(format!(
            "{}/../../{name}.musicxml",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    fn follower(xml: &str, bars: &str, hands: score::Hands) -> (Cue, WaitFollower) {
        let mut l = loaded(xml, bars);
        l.segment.hands = hands;
        let c = cue(&l, 60.0, 0);
        let f = WaitFollower::new(&c);
        (c, f)
    }

    fn expected_pitches(f: &WaitFollower) -> Vec<u8> {
        let mut p = f.expected().unwrap().pitches.to_vec();
        p.sort();
        p
    }

    #[test]
    fn a_chord_waits_for_all_its_keys_in_any_order() {
        // Bar 1 opens with E4 over C3, then G4 and E4.
        let (_, mut f) = follower(
            &score("corpus/scores/repeat_endings"),
            "1",
            score::Hands::Both,
        );
        assert_eq!(expected_pitches(&f), [48, 64]);
        assert_eq!(f.expected().unwrap().notes.len(), 2);
        // The upper key first, held as long as it takes; again, no matter.
        assert_eq!(f.note_on(64), Step::Heard);
        assert_eq!(f.note_on(64), Step::Heard);
        assert_eq!(f.expected().unwrap().heard, [64]);
        assert_eq!(f.expected().unwrap().index, 0);
        assert_eq!(f.note_on(48), Step::Advanced);
        assert_eq!(f.expected().unwrap().index, 1);
        assert!(f.expected().unwrap().heard.is_empty());
        assert_eq!(expected_pitches(&f), [67]);
    }

    #[test]
    fn a_wrong_key_is_told_and_changes_nothing() {
        let (_, mut f) = follower(
            &score("corpus/scores/repeat_endings"),
            "1",
            score::Hands::Both,
        );
        assert_eq!(f.note_on(64), Step::Heard);
        // G4 is the next onset's key: still wrong here, nothing skipped,
        // and the key already heard stays heard.
        assert_eq!(f.note_on(67), Step::Wrong);
        assert_eq!(f.note_on(61), Step::Wrong);
        let e = f.expected().unwrap();
        assert_eq!((e.index, e.heard), (0, &[64u8][..]));
        assert_eq!(f.note_on(48), Step::Advanced);
        assert_eq!(f.note_on(67), Step::Advanced);
    }

    #[test]
    fn repeats_are_played_in_order_and_the_end_completes() {
        let (c, mut f) = follower(
            &score("corpus/scores/repeat_endings"),
            "all",
            score::Hands::Both,
        );
        // 1 2 3 (first ending) 1 2 4 5, each bar once in the cue's order.
        let measures: Vec<usize> = c.bars.iter().map(|b| b.measure).collect();
        assert_eq!(measures, [0, 1, 2, 0, 1, 3, 4]);
        let mut bars = Vec::new();
        let n = c.onsets.len();
        for (i, o) in c.onsets.iter().enumerate() {
            let e = f.expected().unwrap();
            assert_eq!((e.index, e.of), (i, n));
            bars.push(e.bar);
            let (last, rest) = o.pitches.split_last().unwrap();
            for &p in rest {
                assert_eq!(f.note_on(p), Step::Heard);
            }
            let step = f.note_on(*last);
            assert_eq!(
                step,
                if i + 1 == n {
                    Step::Completed
                } else {
                    Step::Advanced
                }
            );
        }
        bars.dedup();
        assert_eq!(bars, [0, 1, 2, 3, 4, 5, 6]);
        // Bar 5's C4 is tied over from bar 4 and is not struck again: its
        // only onset is the left hand's C3.
        assert_eq!(c.onsets.last().unwrap().pitches, [48]);
        assert!(f.completed());
        assert_eq!(f.expected(), None);
        assert_eq!(f.note_on(60), Step::After);
        assert_eq!(f.played(), n);
    }

    #[test]
    fn a_one_hand_segment_waits_for_that_hand_only() {
        let xml = score("corpus/scores/repeat_endings");
        let (c, mut f) = follower(&xml, "1-2", score::Hands::Right);
        assert_eq!(c.onsets.len(), 6);
        assert_eq!(expected_pitches(&f), [64]);
        // The left hand's C3 is no part of it.
        assert_eq!(f.note_on(48), Step::Wrong);
        assert_eq!(f.note_on(64), Step::Advanced);

        let (c, mut f) = follower(&xml, "1-2", score::Hands::Left);
        assert_eq!(c.onsets.len(), 2);
        assert_eq!(f.note_on(64), Step::Wrong);
        assert_eq!(f.note_on(48), Step::Advanced);
        assert_eq!(f.expected().unwrap().bar, 1);
        assert_eq!(f.note_on(43), Step::Completed);
    }

    #[test]
    fn played_through_replays_the_keys() {
        let (c, _) = follower(
            &score("corpus/scores/repeat_endings"),
            "1-2",
            score::Hands::Left,
        );
        assert_eq!(played_through(&c, [70, 48, 50, 43]), 2);
        assert_eq!(played_through(&c, [70, 48, 50, 43, 48]), 2);
        assert_eq!(played_through(&c, [48]), 1);
        assert_eq!(played_through(&c, [43, 48]), 1);
    }

    #[test]
    fn a_mid_piece_segment_counts_its_bars_from_its_first() {
        // Bars 2-4 unfold as 2, 3 (first ending), 1, 2, 4: the follower's
        // bars index the cue's, which start at bar 2.
        let (c, mut f) = follower(
            &score("corpus/scores/repeat_endings"),
            "2-4",
            score::Hands::Left,
        );
        let measures: Vec<usize> = c.bars.iter().map(|b| b.measure).collect();
        assert_eq!(measures, [1, 2, 0, 1, 3]);
        let bars: Vec<usize> = c.onsets.iter().map(|o| o.bar).collect();
        // G2 in bar 2; C3 and E3 in bar 3; C3, G2, C3 in bars 1, 2, 4.
        assert_eq!(bars, [0, 1, 1, 2, 3, 4]);
        assert_eq!(f.expected().unwrap().bar, 0);
        let mut seen = vec![0];
        for &p in &[43, 48, 52, 48, 43] {
            assert_eq!(f.note_on(p), Step::Advanced);
            seen.push(f.expected().unwrap().bar);
        }
        assert_eq!(seen, [0, 1, 1, 2, 3, 4]);
        assert_eq!(f.expected().unwrap().bar, 4);
        assert_eq!(f.note_on(48), Step::Completed);
    }

    #[test]
    fn a_grace_note_is_neither_right_nor_wrong() {
        // Bar 1 with a grace D4 before its first beat.
        let xml = score("corpus/scores/repeat_endings").replacen(
            r#"<note><pitch><step>E</step><octave>4</octave></pitch>"#,
            r#"<note><grace/><pitch><step>D</step><octave>4</octave></pitch><voice>1</voice><type>eighth</type><staff>1</staff></note>
      <note><pitch><step>E</step><octave>4</octave></pitch>"#,
            1,
        );
        let (c, mut f) = follower(&xml, "1-2", score::Hands::Right);
        assert_eq!(c.onsets.len(), 6);
        assert_eq!(f.note_on(62), Step::Grace);
        assert_eq!(f.note_on(64), Step::Advanced);
        // Anywhere in bar 1.
        assert_eq!(f.note_on(62), Step::Grace);
        assert_eq!(f.note_on(67), Step::Advanced);
        assert_eq!(f.note_on(64), Step::Advanced);
        // Bar 2 has no grace note: a stray key is wrong, and its D4 is a
        // note of its own.
        assert_eq!(f.expected().unwrap().bar, 1);
        assert_eq!(f.note_on(60), Step::Wrong);
        assert_eq!(f.note_on(62), Step::Advanced);
    }

    #[test]
    fn a_segment_with_nothing_to_play_expects_nothing() {
        let f = WaitFollower {
            onsets: vec![],
            at: 0,
            heard: vec![],
        };
        assert!(f.completed());
        assert_eq!(f.expected(), None);
    }
}
