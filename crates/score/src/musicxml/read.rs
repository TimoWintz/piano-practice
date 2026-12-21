//! The first phase: walk every part's measures in document order and
//! collect what they write, before anything is decided about who plays it.

use super::{child, child_text, parse_int, step_semitone, written_pitch, Flags};
use crate::{Hand, Measure, NoteId, TempoMark, TimeSig, WrittenNote, Q};
use anyhow::{anyhow, bail, Result};
use roxmltree::Node;
use std::collections::HashMap;

/// What the parts write, as read so far.
pub(super) struct Reading {
    version: u32,
    pub flags: Flags,
    /// Notation found in one part's notes, as (part, measure, what): flagged
    /// once the parts the player plays are known, since an accompaniment's
    /// grace notes or ornaments do not change what the player is expected to
    /// play.
    pub part_flags: Vec<(usize, usize, &'static str)>,
    /// Grace notes as (part, measure, pitch), kept for the parts played.
    pub graces: Vec<(usize, usize, u8)>,
    pub measures: Vec<Measure>,
    /// Whether any part so far writes a time signature at each measure's
    /// start.
    pub time_declared: Vec<bool>,
    /// The time signature a measure changes to, anywhere in it: the next
    /// measure is in it unless that one declares its own.
    pub time_changed: Vec<Option<TimeSig>>,
    /// How far each measure's content reaches, in the longest part.
    pub content_len: Vec<Q>,
    pub notes: Vec<WrittenNote>,
    /// The clef sign each note is written under, by index in `notes`.
    pub note_clefs: Vec<Option<String>>,
    /// Every `<note>` element so far, kept or not: version 2's note IDs.
    note_elements: u32,
    pub tempos: Vec<TempoMark>,
    /// How many staves each part has.
    pub part_staves: Vec<u32>,
}

/// What carries from one measure of a part to the next.
struct PartState {
    divisions: i64,
    time: TimeSig,
    staves: u32,
    clefs: HashMap<u32, String>,
    /// The ending a bracket started in an earlier measure is still open on.
    current_ending: Option<Vec<u32>>,
}

/// What one measure of one part writes.
struct MeasureState {
    pos: Q,
    max_pos: Q,
    last_onset: Q,
    forward_repeat: bool,
    backward_repeat: Option<u32>,
    ending_stop: bool,
    this_ending: Option<Vec<u32>>,
    time_at_start: TimeSig,
    declares_time: bool,
    changes_time: Option<TimeSig>,
}

impl MeasureState {
    fn new(time: TimeSig) -> MeasureState {
        MeasureState {
            pos: Q::from_integer(0),
            max_pos: Q::from_integer(0),
            last_onset: Q::from_integer(0),
            forward_repeat: false,
            backward_repeat: None,
            ending_stop: false,
            this_ending: None,
            time_at_start: time,
            declares_time: false,
            changes_time: None,
        }
    }

    fn advance(&mut self, by: Q) {
        self.pos += by;
        if self.pos > self.max_pos {
            self.max_pos = self.pos;
        }
    }

    /// The endings this measure is in.
    fn endings(&self, current: &Option<Vec<u32>>) -> Vec<u32> {
        self.this_ending
            .clone()
            .or_else(|| current.clone())
            .unwrap_or_default()
    }
}

impl Reading {
    pub fn new(version: u32) -> Reading {
        Reading {
            version,
            flags: Flags::default(),
            part_flags: Vec::new(),
            graces: Vec::new(),
            measures: Vec::new(),
            time_declared: Vec::new(),
            time_changed: Vec::new(),
            content_len: Vec::new(),
            notes: Vec::new(),
            note_clefs: Vec::new(),
            note_elements: 0,
            tempos: Vec::new(),
            part_staves: Vec::new(),
        }
    }

    /// Read part `pi`, which must have as many measures as the first.
    pub fn part(&mut self, pi: usize, part: Node) -> Result<()> {
        let mut st = PartState {
            divisions: 1,
            time: TimeSig {
                beats: 4,
                beat_type: 4,
            },
            staves: 1,
            clefs: HashMap::new(),
            current_ending: None,
        };
        let part_measures: Vec<Node> = part
            .children()
            .filter(|c| c.has_tag_name("measure"))
            .collect();
        if pi > 0 && part_measures.len() != self.measures.len() {
            bail!(
                "part {} has {} measures but part 1 has {}",
                pi + 1,
                part_measures.len(),
                self.measures.len()
            );
        }
        for (mi, m) in part_measures.iter().enumerate() {
            let mut ms = MeasureState::new(st.time);
            for el in m.children().filter(|c| c.is_element()) {
                match el.tag_name().name() {
                    "attributes" => attributes(el, &mut st, &mut ms),
                    "note" => self.note(pi, mi, el, &st, &mut ms)?,
                    "backup" => {
                        let d = parse_int(child_text(el, "duration")).unwrap_or(0);
                        ms.pos -= Q::new(d, st.divisions);
                        if ms.pos < Q::from_integer(0) {
                            ms.pos = Q::from_integer(0);
                        }
                    }
                    "forward" => {
                        let d = parse_int(child_text(el, "duration")).unwrap_or(0);
                        ms.advance(Q::new(d, st.divisions));
                    }
                    "barline" => self.barline(el, &mut st, &mut ms),
                    "direction" | "sound" => self.direction(mi, el, ms.pos),
                    _ => {}
                }
            }
            self.measure(pi, mi, *m, &ms, &st.current_ending);
            if ms.ending_stop {
                st.current_ending = None;
            }
        }
        self.part_staves.push(st.staves);
        Ok(())
    }

    /// A `<note>`: kept as a [`WrittenNote`] unless it is a grace, cue or
    /// unpitched note.
    fn note(
        &mut self,
        pi: usize,
        mi: usize,
        el: Node,
        st: &PartState,
        ms: &mut MeasureState,
    ) -> Result<()> {
        let element_id = self.note_elements;
        self.note_elements += 1;
        let is_chord = child(el, "chord").is_some();
        if child(el, "grace").is_some() {
            self.part_flags.push((pi, mi, "grace note"));
            if let Some(pitch) = child(el, "pitch").and_then(written_pitch) {
                self.graces.push((pi, mi, pitch));
            }
            return Ok(());
        }
        let dur_div = parse_int(child_text(el, "duration")).unwrap_or(0);
        let dur = Q::new(dur_div, st.divisions);
        let onset = if is_chord { ms.last_onset } else { ms.pos };
        if !is_chord {
            ms.last_onset = ms.pos;
            ms.advance(dur);
        }
        if child(el, "cue").is_some() {
            return Ok(());
        }
        let rest = child(el, "rest").is_some();
        if child(el, "unpitched").is_some() {
            self.part_flags.push((pi, mi, "unpitched note"));
            return Ok(());
        }
        let pitch = if rest {
            None
        } else {
            Some(self.pitch(pi, mi, el)?)
        };
        let staff = parse_int(child_text(el, "staff")).unwrap_or(1).max(1) as u32;
        let voice = child_text(el, "voice").unwrap_or("1").to_string();
        let mut tie_start = false;
        let mut tie_stop = false;
        for t in el.children().filter(|c| c.has_tag_name("tie")) {
            match t.attribute("type") {
                Some("start") => tie_start = true,
                Some("stop") => tie_stop = true,
                _ => {}
            }
        }
        let mut staccato = false;
        if let Some(n) = child(el, "notations") {
            for d in n.descendants().filter(|d| d.is_element()) {
                match d.tag_name().name() {
                    "staccato" | "staccatissimo" | "spiccato" => staccato = true,
                    "ornaments" => {
                        if d.children()
                            .any(|c| c.is_element() && !c.has_tag_name("accidental-mark"))
                        {
                            self.part_flags.push((pi, mi, "ornament"));
                        }
                    }
                    "tremolo" => self.part_flags.push((pi, mi, "tremolo")),
                    "fermata" => self.part_flags.push((pi, mi, "fermata")),
                    "tied" if !rest => {
                        // <tied> mirrors <tie>; use it when <tie> is absent.
                        match d.attribute("type") {
                            Some("start") => tie_start = true,
                            Some("stop") => tie_stop = true,
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
        }
        self.note_clefs.push(st.clefs.get(&staff).cloned());
        self.notes.push(WrittenNote {
            id: NoteId(if self.version >= 2 {
                element_id
            } else {
                self.notes.len() as u32
            }),
            element: element_id,
            measure: mi,
            offset: onset,
            duration: dur,
            pitch,
            hand: Hand::Right, // assigned by Players::hand
            part: pi,
            staff,
            voice,
            tie_start: tie_start && !rest,
            tie_stop: tie_stop && !rest,
            staccato,
            accompaniment: false, // assigned by Players::accompaniment
        });
        Ok(())
    }

    /// The MIDI pitch a sounding note writes. Unlike [`written_pitch`] it
    /// fills in a missing step or octave, and fails on a pitch it cannot
    /// play.
    fn pitch(&mut self, pi: usize, mi: usize, el: Node) -> Result<u8> {
        let p = child(el, "pitch")
            .ok_or_else(|| anyhow!("note without pitch in measure {}", mi + 1))?;
        let step = child_text(p, "step")
            .and_then(|s| s.chars().next())
            .unwrap_or('C');
        let alter = child_text(p, "alter")
            .and_then(|a| a.parse::<f64>().ok())
            .unwrap_or(0.0);
        if alter.fract() != 0.0 {
            self.part_flags.push((pi, mi, "microtonal alteration"));
        }
        let octave = parse_int(child_text(p, "octave")).unwrap_or(4) as i32;
        let base =
            step_semitone(step.to_ascii_uppercase()).ok_or_else(|| anyhow!("bad step {step}"))?;
        let midi = (octave + 1) * 12 + base + alter.round() as i32;
        if !(0..128).contains(&midi) {
            bail!("pitch out of MIDI range in measure {}", mi + 1);
        }
        Ok(midi as u8)
    }

    /// A `<barline>`: repeat signs, ending brackets, and jumps not unfolded.
    fn barline(&mut self, el: Node, st: &mut PartState, ms: &mut MeasureState) {
        if let Some(r) = child(el, "repeat") {
            match r.attribute("direction") {
                Some("forward") => ms.forward_repeat = true,
                Some("backward") => {
                    let times = r
                        .attribute("times")
                        .and_then(|t| t.parse().ok())
                        .unwrap_or(0);
                    ms.backward_repeat = Some(times);
                }
                _ => {}
            }
        }
        if let Some(e) = child(el, "ending") {
            let numbers: Vec<u32> = e
                .attribute("number")
                .unwrap_or("")
                .split(|c: char| !c.is_ascii_digit())
                .filter_map(|x| x.parse().ok())
                .collect();
            match e.attribute("type") {
                Some("start") => {
                    st.current_ending = Some(numbers.clone());
                    ms.this_ending = Some(numbers);
                }
                Some("stop") | Some("discontinue") => {
                    if ms.this_ending.is_none()
                        && st.current_ending.is_none()
                        && !numbers.is_empty()
                    {
                        ms.this_ending = Some(numbers);
                    }
                    ms.ending_stop = true;
                }
                _ => {}
            }
        }
        if el
            .children()
            .any(|c| c.has_tag_name("segno") || c.has_tag_name("coda"))
        {
            self.flags.add(None, "segno/coda jump (not unfolded)");
        }
    }

    /// A `<direction>` or `<sound>` at `pos` in measure `mi`: tempo marks,
    /// and jumps not unfolded.
    fn direction(&mut self, mi: usize, el: Node, pos: Q) {
        let sounds: Vec<Node> = if el.has_tag_name("sound") {
            vec![el]
        } else {
            el.descendants()
                .filter(|d| d.has_tag_name("sound"))
                .collect()
        };
        for s in sounds {
            if let Some(t) = s.attribute("tempo").and_then(|t| t.parse::<f64>().ok()) {
                if t > 0.0 && t.is_finite() {
                    self.tempos.push(TempoMark {
                        measure: mi,
                        offset: pos,
                        bpm: t,
                    });
                }
            }
            for a in ["dacapo", "dalsegno", "tocoda", "fine", "segno", "coda"] {
                if s.attribute(a).is_some() {
                    self.flags.add(None, "D.C./D.S./coda jump (not unfolded)");
                }
            }
        }
        if el.has_tag_name("direction") {
            for d in el.descendants() {
                if d.has_tag_name("segno") || d.has_tag_name("coda") {
                    self.flags.add(None, "segno/coda jump (not unfolded)");
                }
            }
        }
    }

    /// Record what measure `mi` of part `pi` says about the measure itself:
    /// the first part makes the [`Measure`], later ones add to it.
    fn measure(
        &mut self,
        pi: usize,
        mi: usize,
        m: Node,
        ms: &MeasureState,
        current_ending: &Option<Vec<u32>>,
    ) {
        if pi == 0 {
            self.measures.push(Measure {
                index: mi,
                number: m
                    .attribute("number")
                    .map(str::to_string)
                    .unwrap_or_else(|| (mi + 1).to_string()),
                time: ms.time_at_start,
                duration: Q::from_integer(0),
                implicit: m.attribute("implicit") == Some("yes"),
                forward_repeat: ms.forward_repeat,
                backward_repeat: ms.backward_repeat,
                endings: ms.endings(current_ending),
            });
            self.content_len.push(ms.max_pos);
            self.time_declared.push(ms.declares_time);
            self.time_changed.push(ms.changes_time);
            return;
        }
        if self.version >= 3 {
            // Repeats, endings and time signatures may be written in any
            // part (a duet's primo is often not the first): take each from
            // whichever part has it. Earlier versions read them from the
            // first part only.
            let m = &mut self.measures[mi];
            m.forward_repeat |= ms.forward_repeat;
            m.backward_repeat = match (m.backward_repeat, ms.backward_repeat) {
                (None, b) | (Some(0), b @ Some(_)) => b,
                (a, _) => a,
            };
            if m.endings.is_empty() {
                m.endings = ms.endings(current_ending);
            }
            if ms.declares_time && !self.time_declared[mi] {
                m.time = ms.time_at_start;
                self.time_declared[mi] = true;
            }
            if self.time_changed[mi].is_none() {
                self.time_changed[mi] = ms.changes_time;
            }
        }
        if ms.max_pos > self.content_len[mi] {
            self.content_len[mi] = ms.max_pos;
        }
    }
}

/// An `<attributes>`: divisions, time signature, staves and clefs.
fn attributes(el: Node, st: &mut PartState, ms: &mut MeasureState) {
    if let Some(d) = parse_int(child_text(el, "divisions")) {
        if d > 0 {
            st.divisions = d;
        }
    }
    if let Some(t) = child(el, "time") {
        let beats: u32 = child_text(t, "beats")
            .map(|b| {
                b.split('+')
                    .filter_map(|x| x.trim().parse::<u32>().ok())
                    .sum()
            })
            .unwrap_or(4);
        let beat_type = parse_int(child_text(t, "beat-type")).unwrap_or(4) as u32;
        st.time = TimeSig {
            beats: beats.max(1),
            beat_type: beat_type.max(1),
        };
        ms.changes_time = Some(st.time);
        if ms.pos == Q::from_integer(0) {
            ms.time_at_start = st.time;
            ms.declares_time = true;
        }
    }
    if let Some(s) = parse_int(child_text(el, "staves")) {
        st.staves = st.staves.max(s as u32);
    }
    for c in el.children().filter(|c| c.has_tag_name("clef")) {
        let staff = parse_int(c.attribute("number")).unwrap_or(1).max(1) as u32;
        if let Some(sign) = child_text(c, "sign") {
            st.clefs.insert(staff, sign.to_ascii_uppercase());
        }
    }
}
