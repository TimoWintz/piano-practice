//! Score model for the piano practice app.
//!
//! A [`Score`] is an immutable revision of a MusicXML file. Every written note
//! gets a stable [`NoteId`] within that revision. Repeats are unfolded at
//! import, and each visit to a written note is an [`OccurrenceId`] (note and
//! pass). A [`Segment`] is a range of unfolded measures; it produces the
//! [`ExpectedNote`]s that the evaluator aligns against a take.

mod musicxml;
mod pitch;
mod segment;
mod unfold;

pub use musicxml::{load_file, parse_musicxml};
pub use pitch::{parse_pitch, pitch_name};
pub use segment::{ExpectedNote, Segment};

use num_rational::Rational64;
use num_traits::ToPrimitive;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Musical time in quarter notes.
pub type Q = Rational64;

pub fn q_to_f64(q: Q) -> f64 {
    q.to_f64().unwrap_or(0.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Hand {
    Right,
    Left,
}

impl Hand {
    pub fn short(self) -> &'static str {
        match self {
            Hand::Right => "RH",
            Hand::Left => "LH",
        }
    }
}

impl fmt::Display for Hand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Hand::Right => "right",
            Hand::Left => "left",
        })
    }
}

/// Which hands a segment asks for: both, or one hand alone.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Hands {
    #[default]
    Both,
    Right,
    Left,
}

impl Hands {
    pub const ALL: [Hands; 3] = [Hands::Both, Hands::Right, Hands::Left];

    pub fn includes(self, hand: Hand) -> bool {
        match self {
            Hands::Both => true,
            Hands::Right => hand == Hand::Right,
            Hands::Left => hand == Hand::Left,
        }
    }

    /// The one hand asked for, if only one is.
    pub fn only(self) -> Option<Hand> {
        match self {
            Hands::Both => None,
            Hands::Right => Some(Hand::Right),
            Hands::Left => Some(Hand::Left),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Hands::Both => "both",
            Hands::Right => "right",
            Hands::Left => "left",
        }
    }
}

impl fmt::Display for Hands {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for Hands {
    type Err = String;
    fn from_str(s: &str) -> Result<Hands, String> {
        match s {
            "both" => Ok(Hands::Both),
            "right" => Ok(Hands::Right),
            "left" => Ok(Hands::Left),
            _ => Err(format!("hands must be both, right or left, not {s:?}")),
        }
    }
}

/// Stable ID of a written note within one score revision (document order).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct NoteId(pub u32);

impl fmt::Display for NoteId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "n{}", self.0)
    }
}

/// One visit to a written note in the unfolded score.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct OccurrenceId {
    pub note: NoteId,
    pub pass: u32,
}

impl fmt::Display for OccurrenceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.note, self.pass)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeSig {
    pub beats: u32,
    pub beat_type: u32,
}

impl TimeSig {
    /// Length of one beat in quarter notes.
    pub fn beat_len(&self) -> Q {
        Q::new(4, self.beat_type.max(1) as i64)
    }
    pub fn measure_len(&self) -> Q {
        self.beat_len() * Q::from_integer(self.beats as i64)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Measure {
    /// 0-based index in the written score.
    pub index: usize,
    /// The measure number as printed (MusicXML `number` attribute).
    pub number: String,
    pub time: TimeSig,
    /// Length in quarter notes.
    pub duration: Q,
    pub implicit: bool,
    pub forward_repeat: bool,
    /// `Some(times)` if the measure ends with a backward repeat.
    pub backward_repeat: Option<u32>,
    /// Volta numbers this measure belongs to (empty outside endings).
    pub endings: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WrittenNote {
    pub id: NoteId,
    /// Written measure index.
    pub measure: usize,
    /// Offset from the start of the measure.
    pub offset: Q,
    /// Written duration of this note head.
    pub duration: Q,
    /// MIDI pitch; `None` for a rest.
    pub pitch: Option<u8>,
    pub hand: Hand,
    pub part: usize,
    pub staff: u32,
    pub voice: String,
    pub tie_start: bool,
    pub tie_stop: bool,
    pub staccato: bool,
    /// Set when this note continues a tie: it is not a new attack.
    pub tied_from: Option<NoteId>,
    /// Sounding duration including tied continuations (heads only).
    pub sounding: Q,
}

/// Notation the levels 1–3 evaluator does not handle.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unsupported {
    /// Written measure index, or `None` for the whole score.
    pub measure: Option<usize>,
    pub what: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnfoldedMeasure {
    /// Index in the unfolded score.
    pub index: usize,
    /// Written measure index.
    pub measure: usize,
    /// 1-based visit number of this measure.
    pub pass: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Score {
    /// SHA-256 of the MusicXML text; identifies this immutable revision.
    pub revision: String,
    pub title: String,
    pub tempo_bpm: Option<f64>,
    pub measures: Vec<Measure>,
    pub notes: Vec<WrittenNote>,
    pub unsupported: Vec<Unsupported>,
    pub unfolded: Vec<UnfoldedMeasure>,
    /// Start of each unfolded measure, in quarters from the start of the score.
    pub unfolded_start: Vec<Q>,
}

impl Score {
    pub fn measure_label(&self, measure: usize) -> &str {
        &self.measures[measure].number
    }

    /// How many times each written measure is visited.
    pub fn visits(&self, measure: usize) -> u32 {
        self.unfolded
            .iter()
            .filter(|u| u.measure == measure)
            .count() as u32
    }

    /// Position of a point inside an unfolded measure.
    pub fn position(&self, unfolded: usize, offset: Q) -> Position {
        let u = self.unfolded[unfolded];
        let m = &self.measures[u.measure];
        let beat = q_to_f64(offset / m.time.beat_len()) + 1.0;
        Position {
            bar: m.number.clone(),
            beat: round6(beat),
            pass: u.pass,
            repeated: self.visits(u.measure) > 1,
            unfolded_measure: unfolded,
        }
    }

    /// Find the unfolded measure index for a written measure label and pass.
    pub fn find_unfolded(&self, label: &str, pass: u32) -> Option<usize> {
        self.unfolded
            .iter()
            .find(|u| self.measures[u.measure].number == label && u.pass == pass)
            .map(|u| u.index)
    }

    pub fn note(&self, id: NoteId) -> &WrittenNote {
        &self.notes[id.0 as usize]
    }
}

pub(crate) fn round6(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

/// A score position for reports: bar, beat and repeat pass.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub bar: String,
    /// 1-based beat in the bar's time signature; fractional between beats.
    pub beat: f64,
    pub pass: u32,
    /// Whether the bar is visited more than once (so the pass matters).
    pub repeated: bool,
    pub unfolded_measure: usize,
}

impl fmt::Display for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "bar {} beat {}", self.bar, fmt_beat(self.beat))?;
        if self.repeated {
            write!(f, " (pass {})", self.pass)?;
        }
        Ok(())
    }
}

pub fn fmt_beat(beat: f64) -> String {
    let s = format!("{:.3}", beat);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_string()
}
