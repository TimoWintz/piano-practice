//! A MusicXML reader for the subset the levels 1–3 evaluator handles.
//!
//! It reads `score-partwise` documents: divisions, time signatures, notes,
//! chords, rests, backup/forward, staves, ties, staccato, repeats with
//! endings and tempo. Anything that would change what the player is expected
//! to play but is not modelled (grace notes, ornaments, D.C./D.S. jumps, two
//! voices in one hand...) is listed in [`Score::unsupported`].
//!
//! The player plays one part: the one named *primo* if there is one, as in a
//! piano duet, or else the first. Other parts, such as a duet's secondo or a
//! teacher's accompaniment, are kept as accompaniment and never expected.
//! The exception is a score of exactly two one-staff parts, read as one
//! piano written on two parts: the first is the right hand, the second the
//! left. In a part of two staves the upper staff is the right hand and the
//! lower the left, as engravers place notes on the staff of the hand that
//! plays them. A part of one staff is played by the left hand where it is in
//! bass clef and by the right elsewhere.

use crate::unfold::unfold;
use crate::{
    GraceNote, Hand, Measure, NoteId, OccurrenceId, PartInfo, Score, TempoMark, TiedOccurrence,
    TimeSig, Unsupported, WrittenNote, PARSER_VERSION, Q,
};
use anyhow::{anyhow, bail, Context, Result};
use roxmltree::{Document, Node, ParsingOptions};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::path::Path;

/// Read a `.musicxml`/`.xml` or compressed `.mxl` file.
///
/// Returns the score and the MusicXML text it was parsed from, which is what
/// the event log keeps as the original score revision.
pub fn load_file(path: &Path) -> Result<(Score, String)> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let xml = if bytes.starts_with(b"PK") {
        read_mxl(&bytes)
            .with_context(|| format!("reading compressed MusicXML {}", path.display()))?
    } else {
        String::from_utf8(bytes).context("MusicXML is not valid UTF-8")?
    };
    let score = parse_musicxml(&xml).with_context(|| format!("parsing {}", path.display()))?;
    Ok((score, xml))
}

fn read_mxl(bytes: &[u8]) -> Result<String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
    let mut root_path = None;
    if let Ok(mut f) = zip.by_name("META-INF/container.xml") {
        let mut s = String::new();
        f.read_to_string(&mut s)?;
        let doc = Document::parse(&s)?;
        root_path = doc
            .descendants()
            .find(|n| n.has_tag_name("rootfile"))
            .and_then(|n| n.attribute("full-path"))
            .map(str::to_string);
    }
    let root_path = match root_path {
        Some(p) => p,
        None => (0..zip.len())
            .filter_map(|i| zip.by_index(i).ok().map(|f| f.name().to_string()))
            .find(|n| {
                !n.starts_with("META-INF") && (n.ends_with(".xml") || n.ends_with(".musicxml"))
            })
            .ok_or_else(|| anyhow!("no score inside the .mxl archive"))?,
    };
    let mut f = zip.by_name(&root_path)?;
    let mut s = String::new();
    f.read_to_string(&mut s)?;
    Ok(s)
}

fn child<'a, 'i>(n: Node<'a, 'i>, tag: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.has_tag_name(tag))
}

fn child_text<'a>(n: Node<'a, '_>, tag: &str) -> Option<&'a str> {
    child(n, tag).and_then(|c| c.text()).map(str::trim)
}

fn parse_int(s: Option<&str>) -> Option<i64> {
    s.and_then(|s| s.trim().parse::<f64>().ok())
        .map(|f| f.round() as i64)
}

struct PartState {
    divisions: i64,
    time: TimeSig,
}

/// Read MusicXML text with the current [`PARSER_VERSION`].
pub fn parse_musicxml(xml: &str) -> Result<Score> {
    parse_musicxml_as(xml, PARSER_VERSION)
}

/// Read MusicXML text numbering notes as parser `version` did, for a segment
/// stored under it (see the crate docs).
pub fn parse_musicxml_as(xml: &str, version: u32) -> Result<Score> {
    if !(1..=PARSER_VERSION).contains(&version) {
        bail!("score parser version {version} is not supported (this build reads 1 to {PARSER_VERSION})");
    }
    let opts = ParsingOptions {
        allow_dtd: true,
        ..ParsingOptions::default()
    };
    let doc = Document::parse_with_options(xml, opts).context("invalid XML")?;
    let root = doc.root_element();
    match root.tag_name().name() {
        "score-partwise" => {}
        "score-timewise" => bail!("score-timewise MusicXML is not supported; export as partwise"),
        other => bail!("not a MusicXML score (root element <{other}>)"),
    }

    let title = child(root, "work")
        .and_then(|w| child_text(w, "work-title"))
        .or_else(|| child_text(root, "movement-title"))
        .or_else(|| {
            root.children()
                .filter(|c| c.has_tag_name("credit"))
                .find_map(|c| child_text(c, "credit-words"))
        })
        .filter(|s| !s.is_empty())
        .unwrap_or("Untitled")
        .to_string();

    let parts: Vec<Node> = root.children().filter(|c| c.has_tag_name("part")).collect();
    if parts.is_empty() {
        bail!("the score has no parts");
    }
    let part_names: HashMap<&str, &str> = child(root, "part-list")
        .into_iter()
        .flat_map(|l| l.children().filter(|c| c.has_tag_name("score-part")))
        .filter_map(|p| Some((p.attribute("id")?, child_text(p, "part-name").unwrap_or(""))))
        .collect();

    let mut unsupported: Vec<Unsupported> = Vec::new();
    let mut unsupported_seen: BTreeSet<(Option<usize>, String)> = BTreeSet::new();
    let mut flag = |measure: Option<usize>, what: &str| {
        if unsupported_seen.insert((measure, what.to_string())) {
            unsupported.push(Unsupported {
                measure,
                what: what.to_string(),
            });
        }
    };

    // Notation found in one part's notes, as (part, measure, what): flagged
    // once the parts the player plays are known, since an accompaniment's
    // grace notes or ornaments do not change what the player is expected to
    // play.
    let mut part_flags: Vec<(usize, usize, &str)> = Vec::new();
    // Grace notes as (part, measure, pitch), kept for the parts played.
    let mut graces: Vec<(usize, usize, u8)> = Vec::new();
    let mut measures: Vec<Measure> = Vec::new();
    // Whether any part so far writes a time signature at each measure's start.
    let mut time_declared: Vec<bool> = Vec::new();
    // The time signature a measure changes to, anywhere in it: the next
    // measure is in it unless that one declares its own.
    let mut time_changed: Vec<Option<TimeSig>> = Vec::new();
    let mut content_len: Vec<Q> = Vec::new();
    let mut notes: Vec<WrittenNote> = Vec::new();
    // The clef sign each note is written under, by index in `notes`.
    let mut note_clefs: Vec<Option<String>> = Vec::new();
    // Every `<note>` element so far, kept or not: version 2's note IDs.
    let mut note_elements: u32 = 0;
    let mut tempos: Vec<TempoMark> = Vec::new();
    let mut part_staves: Vec<u32> = Vec::new();

    for (pi, part) in parts.iter().enumerate() {
        let mut st = PartState {
            divisions: 1,
            time: TimeSig {
                beats: 4,
                beat_type: 4,
            },
        };
        let mut staves = 1u32;
        let mut clefs: HashMap<u32, String> = HashMap::new();
        let mut current_ending: Option<Vec<u32>> = None;
        let part_measures: Vec<Node> = part
            .children()
            .filter(|c| c.has_tag_name("measure"))
            .collect();
        if pi > 0 && part_measures.len() != measures.len() {
            bail!(
                "part {} has {} measures but part 1 has {}",
                pi + 1,
                part_measures.len(),
                measures.len()
            );
        }
        for (mi, m) in part_measures.iter().enumerate() {
            let mut pos = Q::from_integer(0);
            let mut max_pos = Q::from_integer(0);
            let mut last_onset = Q::from_integer(0);
            let mut forward_repeat = false;
            let mut backward_repeat: Option<u32> = None;
            let mut ending_stop = false;
            let mut this_ending: Option<Vec<u32>> = None;
            let mut time_at_start = st.time;
            let mut declares_time = false;
            let mut changes_time = None;

            for el in m.children().filter(|c| c.is_element()) {
                match el.tag_name().name() {
                    "attributes" => {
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
                            let beat_type =
                                parse_int(child_text(t, "beat-type")).unwrap_or(4) as u32;
                            st.time = TimeSig {
                                beats: beats.max(1),
                                beat_type: beat_type.max(1),
                            };
                            changes_time = Some(st.time);
                            if pos == Q::from_integer(0) {
                                time_at_start = st.time;
                                declares_time = true;
                            }
                        }
                        if let Some(s) = parse_int(child_text(el, "staves")) {
                            staves = staves.max(s as u32);
                        }
                        for c in el.children().filter(|c| c.has_tag_name("clef")) {
                            let staff = parse_int(c.attribute("number")).unwrap_or(1).max(1) as u32;
                            if let Some(sign) = child_text(c, "sign") {
                                clefs.insert(staff, sign.to_ascii_uppercase());
                            }
                        }
                    }
                    "note" => {
                        let element_id = note_elements;
                        note_elements += 1;
                        let is_chord = child(el, "chord").is_some();
                        if child(el, "grace").is_some() {
                            part_flags.push((pi, mi, "grace note"));
                            if let Some(pitch) = child(el, "pitch").and_then(written_pitch) {
                                graces.push((pi, mi, pitch));
                            }
                            continue;
                        }
                        let dur_div = parse_int(child_text(el, "duration")).unwrap_or(0);
                        let dur = Q::new(dur_div, st.divisions);
                        let onset = if is_chord { last_onset } else { pos };
                        if !is_chord {
                            last_onset = pos;
                            pos += dur;
                            if pos > max_pos {
                                max_pos = pos;
                            }
                        }
                        if child(el, "cue").is_some() {
                            continue;
                        }
                        let rest = child(el, "rest").is_some();
                        if child(el, "unpitched").is_some() {
                            part_flags.push((pi, mi, "unpitched note"));
                            continue;
                        }
                        let pitch = if rest {
                            None
                        } else {
                            let p = child(el, "pitch").ok_or_else(|| {
                                anyhow!("note without pitch in measure {}", mi + 1)
                            })?;
                            let step = child_text(p, "step")
                                .and_then(|s| s.chars().next())
                                .unwrap_or('C');
                            let alter = child_text(p, "alter")
                                .and_then(|a| a.parse::<f64>().ok())
                                .unwrap_or(0.0);
                            if alter.fract() != 0.0 {
                                part_flags.push((pi, mi, "microtonal alteration"));
                            }
                            let octave = parse_int(child_text(p, "octave")).unwrap_or(4) as i32;
                            let base = step_semitone(step.to_ascii_uppercase())
                                .ok_or_else(|| anyhow!("bad step {step}"))?;
                            let midi = (octave + 1) * 12 + base + alter.round() as i32;
                            if !(0..128).contains(&midi) {
                                bail!("pitch out of MIDI range in measure {}", mi + 1);
                            }
                            Some(midi as u8)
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
                                        if d.children().any(|c| {
                                            c.is_element() && !c.has_tag_name("accidental-mark")
                                        }) {
                                            part_flags.push((pi, mi, "ornament"));
                                        }
                                    }
                                    "tremolo" => part_flags.push((pi, mi, "tremolo")),
                                    "fermata" => part_flags.push((pi, mi, "fermata")),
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
                        note_clefs.push(clefs.get(&staff).cloned());
                        notes.push(WrittenNote {
                            id: NoteId(if version >= 2 {
                                element_id
                            } else {
                                notes.len() as u32
                            }),
                            element: element_id,
                            measure: mi,
                            offset: onset,
                            duration: dur,
                            pitch,
                            hand: Hand::Right, // assigned below
                            part: pi,
                            staff,
                            voice,
                            tie_start: tie_start && !rest,
                            tie_stop: tie_stop && !rest,
                            staccato,
                            accompaniment: false, // assigned below
                        });
                    }
                    "backup" => {
                        let d = parse_int(child_text(el, "duration")).unwrap_or(0);
                        pos -= Q::new(d, st.divisions);
                        if pos < Q::from_integer(0) {
                            pos = Q::from_integer(0);
                        }
                    }
                    "forward" => {
                        let d = parse_int(child_text(el, "duration")).unwrap_or(0);
                        pos += Q::new(d, st.divisions);
                        if pos > max_pos {
                            max_pos = pos;
                        }
                    }
                    "barline" => {
                        if let Some(r) = child(el, "repeat") {
                            match r.attribute("direction") {
                                Some("forward") => forward_repeat = true,
                                Some("backward") => {
                                    let times = r
                                        .attribute("times")
                                        .and_then(|t| t.parse().ok())
                                        .unwrap_or(0);
                                    backward_repeat = Some(times);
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
                                    current_ending = Some(numbers.clone());
                                    this_ending = Some(numbers);
                                }
                                Some("stop") | Some("discontinue") => {
                                    if this_ending.is_none()
                                        && current_ending.is_none()
                                        && !numbers.is_empty()
                                    {
                                        this_ending = Some(numbers);
                                    }
                                    ending_stop = true;
                                }
                                _ => {}
                            }
                        }
                        if let Some(s) = el
                            .children()
                            .find(|c| c.has_tag_name("segno") || c.has_tag_name("coda"))
                        {
                            let _ = s;
                            flag(None, "segno/coda jump (not unfolded)");
                        }
                    }
                    "direction" | "sound" => {
                        let sounds: Vec<Node> = if el.has_tag_name("sound") {
                            vec![el]
                        } else {
                            el.descendants()
                                .filter(|d| d.has_tag_name("sound"))
                                .collect()
                        };
                        for s in sounds {
                            if let Some(t) =
                                s.attribute("tempo").and_then(|t| t.parse::<f64>().ok())
                            {
                                if t > 0.0 && t.is_finite() {
                                    tempos.push(TempoMark {
                                        measure: mi,
                                        offset: pos,
                                        bpm: t,
                                    });
                                }
                            }
                            for a in ["dacapo", "dalsegno", "tocoda", "fine", "segno", "coda"] {
                                if s.attribute(a).is_some() {
                                    flag(None, "D.C./D.S./coda jump (not unfolded)");
                                }
                            }
                        }
                        if el.has_tag_name("direction") {
                            for d in el.descendants() {
                                if d.has_tag_name("segno") || d.has_tag_name("coda") {
                                    flag(None, "segno/coda jump (not unfolded)");
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }

            if pi == 0 {
                let endings = this_ending
                    .clone()
                    .or_else(|| current_ending.clone())
                    .unwrap_or_default();
                measures.push(Measure {
                    index: mi,
                    number: m
                        .attribute("number")
                        .map(str::to_string)
                        .unwrap_or_else(|| (mi + 1).to_string()),
                    time: time_at_start,
                    duration: Q::from_integer(0),
                    implicit: m.attribute("implicit") == Some("yes"),
                    forward_repeat,
                    backward_repeat,
                    endings,
                });
                content_len.push(max_pos);
                time_declared.push(declares_time);
                time_changed.push(changes_time);
            } else if version >= 3 {
                // Repeats, endings and time signatures may be written in any
                // part (a duet's primo is often not the first): take each
                // from whichever part has it. Earlier versions read them from
                // the first part only.
                let m = &mut measures[mi];
                m.forward_repeat |= forward_repeat;
                m.backward_repeat = match (m.backward_repeat, backward_repeat) {
                    (None, b) | (Some(0), b @ Some(_)) => b,
                    (a, _) => a,
                };
                if m.endings.is_empty() {
                    m.endings = this_ending
                        .clone()
                        .or_else(|| current_ending.clone())
                        .unwrap_or_default();
                }
                if declares_time && !time_declared[mi] {
                    m.time = time_at_start;
                    time_declared[mi] = true;
                }
                if time_changed[mi].is_none() {
                    time_changed[mi] = changes_time;
                }
                if max_pos > content_len[mi] {
                    content_len[mi] = max_pos;
                }
            } else if max_pos > content_len[mi] {
                content_len[mi] = max_pos;
            }
            if ending_stop {
                current_ending = None;
            }
        }
        part_staves.push(staves);
    }

    // A measure no part gives a time signature is in the one the measure
    // before it ended in, whichever part wrote it. Earlier versions carry
    // the first part's only, which it already has.
    if version >= 3 {
        for i in 1..measures.len() {
            if !time_declared[i] {
                measures[i].time = time_changed[i - 1].unwrap_or(measures[i - 1].time);
            }
        }
    }

    // Measure lengths.
    for (m, len) in measures.iter_mut().zip(&content_len) {
        let nominal = m.time.measure_len();
        m.duration = if m.implicit {
            if *len > Q::from_integer(0) {
                *len
            } else {
                nominal
            }
        } else if *len > nominal {
            *len
        } else {
            nominal
        };
    }

    // Repeat counts that the file leaves implicit.
    for i in 0..measures.len() {
        if measures[i].backward_repeat == Some(0) {
            let times = if measures[i].endings.is_empty() {
                2
            } else {
                let mut lo = i;
                while lo > 0 && !measures[lo - 1].endings.is_empty() {
                    lo -= 1;
                }
                let mut hi = i;
                while hi + 1 < measures.len() && !measures[hi + 1].endings.is_empty() {
                    hi += 1;
                }
                let max = (lo..=hi)
                    .flat_map(|k| measures[k].endings.iter().copied())
                    .max()
                    .unwrap_or(2);
                max.max(2)
            };
            measures[i].backward_repeat = Some(times);
        }
    }

    // Parts and hands.
    let names: Vec<String> = parts
        .iter()
        .map(|p| {
            p.attribute("id")
                .and_then(|id| part_names.get(id))
                .map_or_else(String::new, |n| n.trim().to_string())
        })
        .collect();
    let named = |word: &str| names.iter().position(|n| n.to_lowercase().contains(word));
    // Two one-staff parts are one piano, unless they are named as a duet's.
    let split_piano = parts.len() == 2
        && part_staves.iter().all(|&s| s == 1)
        && named("primo").is_none()
        && named("secondo").is_none();
    let player = named("primo")
        .or_else(|| named("secondo").map(|s| usize::from(s == 0)))
        .unwrap_or(0);
    let is_accompaniment = |part: usize| !split_piano && part != player;
    for &(part, measure, what) in &part_flags {
        if !is_accompaniment(part) {
            flag(Some(measure), what);
        }
    }
    if part_staves
        .iter()
        .enumerate()
        .any(|(p, s)| *s > 2 && !is_accompaniment(p))
    {
        flag(None, "more than two staves in a part");
    }
    for (n, clef) in notes.iter_mut().zip(&note_clefs) {
        n.accompaniment = is_accompaniment(n.part);
        n.hand = if split_piano {
            if n.part == 0 {
                Hand::Right
            } else {
                Hand::Left
            }
        } else if part_staves[n.part] > 1 {
            if n.staff == 1 {
                Hand::Right
            } else {
                Hand::Left
            }
        } else if clef.as_deref() == Some("F") {
            Hand::Left
        } else {
            Hand::Right
        };
    }
    let part_info = names
        .into_iter()
        .zip(&part_staves)
        .enumerate()
        .map(|(p, (name, &staves))| PartInfo {
            name,
            staves,
            accompaniment: is_accompaniment(p),
        })
        .collect();

    check_voices(&notes, &mut flag);

    // Tempo markings in document order; several parts may repeat one.
    tempos.sort_by(|a, b| a.measure.cmp(&b.measure).then(a.offset.cmp(&b.offset)));
    tempos.dedup_by(|b, a| a.measure == b.measure && a.offset == b.offset);

    let (unfolded, unfolded_start) = unfold(&measures);

    let mut hasher = Sha256::new();
    hasher.update(xml.as_bytes());
    let revision = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();

    unsupported.sort_by(|a, b| a.measure.cmp(&b.measure).then(a.what.cmp(&b.what)));
    let mut score = Score {
        revision,
        parser_version: version,
        title,
        tempo_bpm: tempos.first().map(|t| t.bpm),
        tempos,
        parts: part_info,
        measures,
        notes,
        unsupported,
        unfolded,
        unfolded_start,
        ties: Vec::new(),
        grace_notes: graces
            .into_iter()
            .filter(|&(part, _, _)| !is_accompaniment(part))
            .map(|(_, measure, pitch)| GraceNote { measure, pitch })
            .collect(),
    };
    score.ties = all_ties(&score);
    Ok(score)
}

/// The MIDI pitch a `<pitch>` element writes, if it is one.
fn written_pitch(p: roxmltree::Node) -> Option<u8> {
    let step = child_text(p, "step")?.chars().next()?;
    let alter = child_text(p, "alter")
        .and_then(|a| a.parse::<f64>().ok())
        .unwrap_or(0.0);
    let octave = parse_int(child_text(p, "octave"))? as i32;
    let base = step_semitone(step.to_ascii_uppercase())?;
    u8::try_from((octave + 1) * 12 + base + alter.round() as i32)
        .ok()
        .filter(|&m| m < 128)
}

/// The visits that continue a tie, followed over the whole unfolded score.
fn all_ties(score: &Score) -> Vec<TiedOccurrence> {
    let Some(last) = score.unfolded.len().checked_sub(1) else {
        return Vec::new();
    };
    let mut out: Vec<TiedOccurrence> = crate::ties::attacks(score, 0, last)
        .into_iter()
        .flat_map(|a| {
            let head = OccurrenceId {
                note: a.note.id,
                pass: a.pass,
            };
            a.continuations
                .into_iter()
                .map(move |occurrence| TiedOccurrence { occurrence, head })
        })
        .collect();
    out.sort();
    out
}

/// Flag measures where one hand has two voices sounding at once.
fn check_voices(notes: &[WrittenNote], flag: &mut impl FnMut(Option<usize>, &str)) {
    let mut by: HashMap<(usize, Hand), Vec<&WrittenNote>> = HashMap::new();
    for n in notes
        .iter()
        .filter(|n| n.pitch.is_some() && !n.accompaniment)
    {
        by.entry((n.measure, n.hand)).or_default().push(n);
    }
    let mut keys: Vec<_> = by.keys().copied().collect();
    keys.sort();
    for key in keys {
        let ns = &by[&key];
        let overlap = ns.iter().any(|a| {
            ns.iter().any(|b| {
                a.voice != b.voice
                    && a.offset < b.offset + b.duration
                    && b.offset < a.offset + a.duration
            })
        });
        if overlap {
            flag(Some(key.0), "two voices in one hand");
        }
    }
}

/// Semitones above C of a note's step (`C` to `B`).
fn step_semitone(step: char) -> Option<i32> {
    Some(match step {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    })
}
