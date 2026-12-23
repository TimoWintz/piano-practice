//! Takes heard by a microphone, for a piano with no MIDI.
//!
//! The sound becomes notes in two steps. While the player plays, notes
//! likely enough go on to the capture as keys pressed, so the score is
//! followed, wait mode waits and the take ends as with MIDI
//! ([`Ear::hears`]). Once the take is over, all of its sound is listened to
//! again and [`settle`] decides what was played, with the score in hand: a
//! doubtful sound counts as the note written there, if it comes when that
//! note is due, and not as an extra note. A note clearly heard counts
//! whatever the score says, and a note not heard at all stays missed.
//!
//! The sound of a note holds its octave's, so a key struck together with
//! the one an octave (or a twelfth, or two octaves) below is all but
//! inaudible beside it ([`veiled`]). There the player gets the benefit of
//! the doubt: the note written needs hardly any sign of its own, and one
//! that is not written is not held against them.
//!
//! What cannot be told from sound is left out of the take (see
//! [`RawTake::by_ear`]).

use crate::cue::Cue;
use crate::wait::WaitFollower;
use eval::{NoteStatus, Thresholds};
use hearing::Heard;
use midi_io::{RawTake, TimedMessage, MICROPHONE};
use score::ExpectedNote;

/// During the take, how sure a note of the segment, and any other, must be.
const LIVE_WRITTEN: f32 = 0.4;
const LIVE_OTHER: f32 = 0.85;
/// In wait mode, the same for a note of the onset waited for, one of them
/// veiled by another, and others: a wrong key said to be wrong must be one.
const WAIT_EXPECTED: f32 = 0.1;
const WAIT_VEILED: f32 = 0.01;
const WAIT_OTHER: f32 = 0.9;
/// After the take: a note taken for played before the score is looked at.
const FIRST: f32 = 0.5;
/// A note written there, at the time it was due, and one veiled.
const WRITTEN: f32 = 0.02;
const VEILED: f32 = 0.001;
/// A note not written there.
const OTHER: f32 = 0.9;
/// Keys struck within this of each other, in seconds, sound as one.
const TOGETHER: f64 = 0.06;
/// How far from when it was due a doubtful note may be, in ms.
const DUE_WITHIN: f64 = 100.0;
/// MIDI wants to know how hard a key was struck; it is not known.
const VELOCITY: u8 = 64;

/// Whether a key's sound is lost in that of `below`, struck with it: among
/// its first harmonics.
fn veiled(pitch: u8, below: u8) -> bool {
    matches!(pitch.checked_sub(below), Some(12 | 19 | 24 | 28 | 31 | 36))
}

/// Whether two keys struck together sound alike, whichever is the lower.
fn alike(a: u8, b: u8) -> bool {
    veiled(a, b) || veiled(b, a)
}

/// Decides during the take which notes heard are keys pressed.
pub struct Ear {
    written: Vec<u8>,
    /// In wait mode, the score as the notes heard move it on.
    wait: Option<WaitFollower>,
}

impl Ear {
    pub fn new(cue: &Cue, wait: bool) -> Ear {
        let grace = cue.grace_notes.iter().map(|g| g.pitch);
        let onsets = cue.onsets.iter().flat_map(|o| o.pitches.iter().copied());
        Ear {
            written: onsets.chain(grace).collect(),
            wait: wait.then(|| WaitFollower::new(cue)),
        }
    }

    /// Whether `h` counts as a key pressed.
    pub fn hears(&mut self, h: &Heard) -> bool {
        let Some(wait) = &mut self.wait else {
            let written = self.written.contains(&h.pitch);
            return h.sure >= if written { LIVE_WRITTEN } else { LIVE_OTHER };
        };
        let mut need = WAIT_OTHER;
        if let Some(e) = wait.expected() {
            let of_onset = |test: fn(u8, u8) -> bool| e.pitches.iter().any(|&p| test(h.pitch, p));
            if e.pitches.contains(&h.pitch) {
                need = match of_onset(veiled) {
                    true => WAIT_VEILED,
                    false => WAIT_EXPECTED,
                };
            } else if of_onset(alike) {
                return false;
            }
        }
        let hears = h.sure >= need;
        if hears {
            wait.note_on(h.pitch);
        }
        hears
    }
}

/// The message of a key heard.
pub fn key(pitch: u8) -> Vec<u8> {
    vec![0x90, pitch, VELOCITY]
}

/// The take that `heard` makes, given the notes `expected` in it. `heard`
/// is on the take's clock, in order.
pub fn settle(
    expected: &[ExpectedNote],
    heard: &[Heard],
    target_bpm: f64,
    microphone: &str,
    end_us: u64,
) -> RawTake {
    let written: Vec<u8> = expected.iter().map(|n| n.pitch).collect();
    let mut kept: Vec<bool> = heard.iter().map(|h| h.sure >= FIRST).collect();
    // What is written where depends on where the player was, which depends
    // on what was played: twice is enough.
    for _ in 0..2 {
        let played: Vec<usize> = (0..heard.len()).filter(|&i| kept[i]).collect();
        let raw = take(played.iter().map(|&i| &heard[i]), microphone, end_us);
        let e = eval::evaluate(expected, &raw, target_bpm, &Thresholds::default());
        // The evaluation counts notes by onset, then pitch.
        let mut order = played;
        order.sort_by_key(|&i| (us(&heard[i]), heard[i].pitch));
        let due = due(&e);
        let mut next = kept.clone();
        // Whether a note played with one at `at` seconds passes `test`.
        let with = |at: f64, test: &dyn Fn(u8) -> bool| {
            let mut played = (0..heard.len()).filter(|&i| kept[i]);
            played.any(|i| (heard[i].at - at).abs() <= TOGETHER && test(heard[i].pitch))
        };
        // A note that is not written there.
        let stray = |i: usize| {
            let h = &heard[i];
            h.sure >= OTHER && !with(h.at, &|p| written.contains(&p) && alike(h.pitch, p))
        };
        for x in &e.alignment.extras {
            // A passage played again is not written where it is heard.
            next[order[x.played]] = x.in_restart || stray(order[x.played]);
        }
        for n in &e.alignment.notes {
            if n.status == NoteStatus::Correct {
                continue;
            }
            let Some(at) = due[n.group] else { continue };
            // The surest sound of the note written, near when it was due.
            let there = (0..heard.len())
                .filter(|&i| !kept[i] && heard[i].pitch == n.written)
                .filter(|&i| (heard[i].at * 1000.0 - at).abs() <= DUE_WITHIN)
                .filter(|&i| {
                    let need = match with(heard[i].at, &|p| veiled(n.written, p)) {
                        true => VEILED,
                        false => WRITTEN,
                    };
                    heard[i].sure >= need
                })
                .max_by(|&a, &b| heard[a].sure.total_cmp(&heard[b].sure));
            if let Some(i) = there {
                next[i] = true;
            }
            if let Some(p) = n.played {
                next[order[p]] = stray(order[p]);
            }
        }
        if next == kept {
            break;
        }
        kept = next;
    }
    let played = heard.iter().zip(&kept).filter(|(_, k)| **k).map(|(h, _)| h);
    take(played, microphone, end_us)
}

/// When each onset was due, in ms: when it was played, or, if it was not
/// heard, between those around it.
fn due(e: &eval::Evaluation) -> Vec<Option<f64>> {
    let groups = &e.alignment.groups;
    (0..groups.len())
        .map(|g| {
            groups[g].t_ms.or_else(|| {
                let before = groups[..g].iter().rev().find(|x| x.t_ms.is_some())?;
                let after = groups[g..].iter().find(|x| x.t_ms.is_some())?;
                let (a, b) = (before.t_ms?, after.t_ms?);
                let along = (groups[g].onset_q - before.onset_q) / (after.onset_q - before.onset_q);
                Some(a + (b - a) * along)
            })
        })
        .collect()
}

fn us(h: &Heard) -> u64 {
    (h.at * 1e6).max(0.0) as u64
}

fn take<'a>(played: impl Iterator<Item = &'a Heard>, microphone: &str, end_us: u64) -> RawTake {
    let messages: Vec<TimedMessage> = played
        .map(|h| TimedMessage {
            t_us: us(h),
            bytes: key(h.pitch),
        })
        .collect();
    let last = messages.last().map_or(0, |m| m.t_us);
    RawTake {
        device: Some(format!("{MICROPHONE}{microphone}")),
        messages,
        end_us: end_us.max(last),
        capture_failure: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::loaded;

    /// Bars 1–2 of the score at 60: the notes to play, and each heard when
    /// it is due, as sure as can be.
    fn played() -> (Vec<ExpectedNote>, Vec<Heard>) {
        let xml = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/scores/repeat_endings.musicxml"
        ))
        .unwrap();
        let l = loaded(&xml, "1-2");
        let expected = l.segment.expected_notes(&l.score);
        let heard = expected
            .iter()
            .map(|n| Heard {
                at: 1.0 + score::q_to_f64(n.onset),
                pitch: n.pitch,
                sure: 0.99,
            })
            .collect();
        (expected, heard)
    }

    fn settled(expected: &[ExpectedNote], heard: &mut [Heard]) -> eval::Metrics {
        heard.sort_by(|a, b| a.at.total_cmp(&b.at));
        let raw = settle(expected, heard, 60.0, "test", 20_000_000);
        assert!(raw.by_ear());
        eval::evaluate(expected, &raw, 60.0, &Thresholds::default()).metrics
    }

    #[test]
    fn a_doubtful_note_counts_where_it_is_written() {
        let (expected, mut heard) = played();
        let clean = settled(&expected, &mut heard);
        assert_eq!(clean.notes_correct as usize, expected.len());
        // The sound says nothing of how the keys were struck and held.
        assert_eq!(clean.right.velocity_mean, None);
        assert_eq!(clean.right.duration_ratio_median, None);

        heard[2].sure = 0.1;
        let m = settled(&expected, &mut heard);
        assert_eq!((m.missed, m.extra), (0, 0), "doubtful, but due there");
        heard[2].at += 0.25;
        let m = settled(&expected, &mut heard);
        assert_eq!((m.missed, m.extra), (1, 0), "doubtful, and not then");
        heard.remove(2);
        let m = settled(&expected, &mut heard);
        assert_eq!((m.missed, m.extra), (1, 0), "not heard at all");
    }

    #[test]
    fn a_note_not_written_counts_when_it_is_clear() {
        let (expected, heard) = played();
        let with = |at: f64, pitch: u8, sure: f32| {
            let mut heard = heard.clone();
            heard.push(Heard { at, pitch, sure });
            let m = settled(&expected, &mut heard);
            assert_eq!((m.missed, m.wrong), (0, 0));
            m.extra
        };
        let (at, pitch) = (heard[0].at, heard[0].pitch);
        assert_eq!(with(at + 0.5, pitch + 1, 0.95), 1);
        assert_eq!(with(at + 0.5, pitch + 1, 0.7), 0, "doubtful");
        assert_eq!(with(at, pitch + 24, 0.95), 0, "the sound of the note below");
    }

    #[test]
    fn a_wrong_note_is_told_from_the_one_written() {
        let (expected, mut heard) = played();
        let i = heard.len() - 1;
        heard[i].pitch += 1;
        let m = settled(&expected, &mut heard);
        assert_eq!((m.wrong, m.missed, m.extra), (1, 0, 0));
    }

    #[test]
    fn nothing_heard_is_an_empty_take() {
        let (expected, _) = played();
        assert_eq!(settled(&expected, &mut []).played_notes, 0);
    }
}
