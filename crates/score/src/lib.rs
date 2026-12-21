//! Score model for the piano practice app.
//!
//! A [`Score`] is an immutable revision of a MusicXML file. Every written note
//! gets a stable [`NoteId`] within that revision. Repeats are unfolded at
//! import, and each visit to a written note is an [`OccurrenceId`] (note and
//! pass). A [`Segment`] is a range of unfolded measures; it produces the
//! [`ExpectedNote`]s that the evaluator aligns against a take.
//!
//! # What the event log depends on
//!
//! The log stores segments as unfolded measure indices and evaluations by
//! [`OccurrenceId`], and re-reads the stored MusicXML on every load. Both
//! numberings are therefore part of the stored format, and how they are
//! derived is versioned by [`PARSER_VERSION`]:
//!
//! - version 1 numbered the notes the reader kept (pitched notes and rests,
//!   not grace, cue or unpitched notes), so reading a grace note would have
//!   renumbered every later note;
//! - version 2 numbers every `<note>` element in document order, kept or
//!   not, so a [`NoteId`] depends on the MusicXML text alone;
//! - version 3 numbers notes as version 2 does, but takes repeats, endings
//!   and time signatures from every part, where earlier versions read them
//!   from the first part only (a duet whose primo is its second part lost
//!   them).
//!
//! Versions 1 and 2 unfold repeats the same way. A stored segment records the version it
//! was defined under and is always read with it ([`parse_musicxml_as`]), and
//! it records its bars ([`Segment::bars_key`]) so a change to unfolding is
//! caught on load rather than silently moving the segment. A change to either
//! numbering must add a version and keep the earlier ones readable.

mod musicxml;
mod segment;
mod ties;
mod unfold;

pub use musicxml::{load_file, parse_musicxml, parse_musicxml_as};
pub use segment::{ExpectedNote, Segment};

/// How note IDs and unfolded measures are numbered; see the crate docs.
pub const PARSER_VERSION: u32 = 3;

use num_rational::Rational64;
use num_traits::ToPrimitive;
use serde::{Deserialize, Serialize};
use std::fmt;
use ts_rs::TS;

/// Musical time in quarter notes.
pub type Q = Rational64;

pub fn q_to_f64(q: Q) -> f64 {
    q.to_f64().unwrap_or(0.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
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
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS,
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

/// Stable ID of a written note within one score revision: under
/// [`PARSER_VERSION`] 2, the index of its `<note>` element among all of the
/// document's `<note>` elements. IDs increase in document order but need not
/// be consecutive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
pub struct NoteId(pub u32);

impl fmt::Display for NoteId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "n{}", self.0)
    }
}

/// One visit to a written note in the unfolded score.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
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
    /// Index of its `<note>` element among all of the document's `<note>`
    /// elements, whatever the parser version: how a drawing of the same
    /// MusicXML finds it.
    #[serde(default)]
    pub element: u32,
    /// Written measure index.
    pub measure: usize,
    /// Offset from the start of the measure.
    pub offset: Q,
    /// Written duration of this note head.
    pub duration: Q,
    /// MIDI pitch; `None` for a rest.
    pub pitch: Option<u8>,
    /// The hand that plays it; for an accompaniment note, the hand its
    /// staff would be played with, which means nothing to the player.
    pub hand: Hand,
    pub part: usize,
    pub staff: u32,
    pub voice: String,
    pub tie_start: bool,
    pub tie_stop: bool,
    pub staccato: bool,
    /// In a part the player does not play, such as a duet's secondo or a
    /// teacher's accompaniment: drawn, never expected.
    #[serde(default)]
    pub accompaniment: bool,
}

/// A note visit that continues a tie rather than striking the key again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TiedOccurrence {
    pub occurrence: OccurrenceId,
    /// The visit that struck the key.
    pub head: OccurrenceId,
}

/// A tempo marking (`<sound tempo>`), in quarter notes per minute.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TempoMark {
    /// Written measure index.
    pub measure: usize,
    /// Offset from the start of the measure.
    pub offset: Q,
    pub bpm: f64,
}

/// A part of the score and whether the player plays it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartInfo {
    pub name: String,
    pub staves: u32,
    pub accompaniment: bool,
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
    /// How the note IDs were numbered ([`PARSER_VERSION`] unless read with
    /// [`parse_musicxml_as`]).
    pub parser_version: u32,
    pub title: String,
    /// The first tempo marking of the piece.
    pub tempo_bpm: Option<f64>,
    /// Every tempo marking, in document order (see [`Score::tempo_at`]).
    pub tempos: Vec<TempoMark>,
    pub parts: Vec<PartInfo>,
    pub measures: Vec<Measure>,
    /// Written notes and rests, in increasing [`NoteId`] order.
    pub notes: Vec<WrittenNote>,
    pub unsupported: Vec<Unsupported>,
    pub unfolded: Vec<UnfoldedMeasure>,
    /// Start of each unfolded measure, in quarters from the start of the score.
    pub unfolded_start: Vec<Q>,
    /// Visits that continue a tie across the whole unfolded score, sorted by
    /// occurrence. A segment starting inside a tie strikes it afresh; see
    /// [`Segment::expected_notes`].
    pub ties: Vec<TiedOccurrence>,
    /// The grace notes of the parts the player plays: not modelled, so
    /// never expected, but a key played for one is not a wrong note.
    #[serde(default)]
    pub grace_notes: Vec<GraceNote>,
    /// Lookups worked out from the notes and the unfolding the first time
    /// they are needed (see [`Score::index`]).
    #[serde(skip)]
    index: std::sync::OnceLock<Index>,
}

/// What [`Score::visits`] and the tie follower look up for every note of a
/// segment, worked out once per score instead of on every call.
#[derive(Clone, Debug, Default)]
pub(crate) struct Index {
    /// How many times each written measure is visited.
    visits: Vec<u32>,
    /// Each written measure's pitched notes, as indices into
    /// [`Score::notes`], by offset and then note id.
    pub(crate) by_measure: Vec<Vec<usize>>,
}

/// A grace note the reader leaves out of the notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraceNote {
    /// Written measure index.
    pub measure: usize,
    pub pitch: u8,
}

impl Score {
    pub fn measure_label(&self, measure: usize) -> &str {
        &self.measures[measure].number
    }

    /// How many times each written measure is visited.
    pub fn visits(&self, measure: usize) -> u32 {
        self.index().visits.get(measure).copied().unwrap_or(0)
    }

    /// The score's lookups, worked out on first use. The notes and the
    /// unfolding of a parsed score do not change, so they stay right.
    pub(crate) fn index(&self) -> &Index {
        self.index.get_or_init(|| {
            let len = self
                .measures
                .len()
                .max(self.notes.iter().map(|n| n.measure + 1).max().unwrap_or(0))
                .max(
                    self.unfolded
                        .iter()
                        .map(|u| u.measure + 1)
                        .max()
                        .unwrap_or(0),
                );
            let mut visits = vec![0u32; len];
            for u in &self.unfolded {
                visits[u.measure] += 1;
            }
            let mut by_measure: Vec<Vec<usize>> = vec![Vec::new(); len];
            for (i, n) in self.notes.iter().enumerate() {
                if n.pitch.is_some() {
                    by_measure[n.measure].push(i);
                }
            }
            for v in &mut by_measure {
                v.sort_by_key(|&i| (self.notes[i].offset, self.notes[i].id));
            }
            Index { visits, by_measure }
        })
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

    /// The note with this ID. Panics if there is none.
    pub fn note(&self, id: NoteId) -> &WrittenNote {
        self.find_note(id)
            .unwrap_or_else(|| panic!("no note {id} in the score"))
    }

    pub fn find_note(&self, id: NoteId) -> Option<&WrittenNote> {
        self.notes
            .binary_search_by_key(&id, |n| n.id)
            .ok()
            .map(|i| &self.notes[i])
    }

    /// The visit that struck the key this visit continues, if it continues
    /// a tie.
    pub fn tied_from(&self, occurrence: OccurrenceId) -> Option<OccurrenceId> {
        self.ties
            .binary_search_by_key(&occurrence, |t| t.occurrence)
            .ok()
            .map(|i| self.ties[i].head)
    }

    /// Whether a written note continues a tie on every visit, so it is never
    /// struck: in a repeat, a note tied into on one pass only is struck on
    /// the other.
    pub fn continues_tie(&self, id: NoteId) -> bool {
        let Some(n) = self.find_note(id) else {
            return false;
        };
        let mut visits = self
            .unfolded
            .iter()
            .filter(|u| u.measure == n.measure)
            .peekable();
        visits.peek().is_some()
            && visits.all(|u| {
                self.tied_from(OccurrenceId {
                    note: id,
                    pass: u.pass,
                })
                .is_some()
            })
    }

    /// Notes the player plays: pitched and not accompaniment.
    pub fn played_notes(&self) -> impl Iterator<Item = &WrittenNote> {
        self.notes
            .iter()
            .filter(|n| n.pitch.is_some() && !n.accompaniment)
    }

    /// The tempo in force at `offset` into unfolded measure `unfolded`: the
    /// last marking before it in playing order.
    pub fn tempo_at(&self, unfolded: usize, offset: Q) -> Option<f64> {
        let mut bpm = None;
        for u in self.unfolded.iter().take(unfolded + 1) {
            for t in self.tempos.iter().filter(|t| t.measure == u.measure) {
                if u.index < unfolded || t.offset <= offset {
                    bpm = Some(t.bpm);
                }
            }
        }
        // A marking only later in the piece still sets its opening tempo.
        bpm.or(self.tempo_bpm)
    }

    /// Tempo markings inside unfolded measures `start..=end` after the start
    /// of `start`, as (quarters from the start of `start`, bpm), in playing
    /// order.
    pub fn tempo_changes(&self, start: usize, end: usize) -> Vec<(Q, f64)> {
        let origin = self.unfolded_start[start];
        let mut out = Vec::new();
        for u in start..=end.min(self.unfolded.len().saturating_sub(1)) {
            let um = self.unfolded[u];
            let mut marks: Vec<&TempoMark> = self
                .tempos
                .iter()
                .filter(|t| t.measure == um.measure)
                .collect();
            marks.sort_by_key(|t| t.offset);
            for t in marks {
                let at = self.unfolded_start[u] - origin + t.offset;
                if at > Q::from_integer(0) {
                    out.push((at, t.bpm));
                }
            }
        }
        out
    }
}

pub(crate) fn round6(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

/// A score position for reports: bar, beat and repeat pass.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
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
