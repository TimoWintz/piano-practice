//! A MusicXML reader for the subset the levels 1–3 evaluator handles.
//!
//! It reads `score-partwise` documents: divisions, time signatures, notes,
//! chords, rests, backup/forward, staves, ties, staccato, repeats with
//! endings and tempo. Anything that would change what the player is expected
//! to play but is not modelled (grace notes, ornaments, D.C./D.S. jumps, two
//! voices in one hand...) is listed in [`Score::unsupported`].

use crate::unfold::unfold;
use crate::{Hand, Measure, NoteId, Score, TimeSig, UnfoldedMeasure, Unsupported, WrittenNote, Q};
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

pub fn parse_musicxml(xml: &str) -> Result<Score> {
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

    let mut measures: Vec<Measure> = Vec::new();
    let mut content_len: Vec<Q> = Vec::new();
    let mut notes: Vec<WrittenNote> = Vec::new();
    let mut tempo_bpm: Option<(usize, f64)> = None;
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
                            if pos == Q::from_integer(0) {
                                time_at_start = st.time;
                            }
                        }
                        if let Some(s) = parse_int(child_text(el, "staves")) {
                            staves = staves.max(s as u32);
                        }
                    }
                    "note" => {
                        let is_chord = child(el, "chord").is_some();
                        if child(el, "grace").is_some() {
                            flag(Some(mi), "grace note");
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
                            flag(Some(mi), "unpitched note");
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
                                flag(Some(mi), "microtonal alteration");
                            }
                            let octave = parse_int(child_text(p, "octave")).unwrap_or(4) as i32;
                            let base = crate::pitch::step_semitone(step.to_ascii_uppercase())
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
                                            flag(Some(mi), "ornament");
                                        }
                                    }
                                    "tremolo" => flag(Some(mi), "tremolo"),
                                    "fermata" => flag(Some(mi), "fermata"),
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
                        notes.push(WrittenNote {
                            id: NoteId(notes.len() as u32),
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
                            tied_from: None,
                            sounding: dur,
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
                                if t > 0.0 && tempo_bpm.is_none_or(|(m0, _)| mi < m0) {
                                    tempo_bpm = Some((mi, t));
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
            } else if max_pos > content_len[mi] {
                content_len[mi] = max_pos;
            }
            if ending_stop {
                current_ending = None;
            }
        }
        part_staves.push(staves);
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

    // Hands.
    if parts.len() > 2 || (parts.len() == 2 && part_staves[0] > 1) {
        flag(None, "more than one instrument");
    }
    if part_staves.iter().any(|s| *s > 2) {
        flag(None, "more than two staves in a part");
    }
    for n in notes.iter_mut() {
        n.hand = if parts.len() == 1 || part_staves[0] > 1 {
            if n.part == 0 && n.staff == 1 {
                Hand::Right
            } else {
                Hand::Left
            }
        } else if n.part == 0 {
            Hand::Right
        } else {
            Hand::Left
        };
    }

    check_voices(&notes, &mut flag);

    let (unfolded, unfolded_start) = unfold(&measures);
    link_ties(&unfolded, &unfolded_start, &mut notes);

    let mut hasher = Sha256::new();
    hasher.update(xml.as_bytes());
    let revision = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();

    unsupported.sort_by(|a, b| a.measure.cmp(&b.measure).then(a.what.cmp(&b.what)));
    Ok(Score {
        revision,
        title,
        tempo_bpm: tempo_bpm.map(|(_, t)| t),
        measures,
        notes,
        unsupported,
        unfolded,
        unfolded_start,
    })
}

/// Merge tied notes: continuations are not new attacks, and the head's
/// sounding duration covers the whole tie.
///
/// Ties are followed in the unfolded order, so a tie from the bar before a
/// repeat into a second ending links to its head on that pass.
fn link_ties(unfolded: &[UnfoldedMeasure], unfolded_start: &[Q], notes: &mut [WrittenNote]) {
    let mut by_measure: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, n) in notes.iter().enumerate().filter(|(_, n)| n.pitch.is_some()) {
        by_measure.entry(n.measure).or_default().push(i);
    }
    for v in by_measure.values_mut() {
        v.sort_by_key(|&i| (notes[i].offset, notes[i].id));
    }
    // key -> (head index, end of the chain so far, length of the chain)
    let mut open: HashMap<(usize, u32, u8), (usize, Q, Q)> = HashMap::new();
    for (u, um) in unfolded.iter().enumerate() {
        let Some(ids) = by_measure.get(&um.measure) else {
            continue;
        };
        for &i in ids {
            let n = &notes[i];
            let key = (n.part, n.staff, n.pitch.unwrap());
            let onset = unfolded_start[u] + n.offset;
            let (tie_stop, tie_start, dur) = (n.tie_stop, n.tie_start, n.duration);
            let mut continued = false;
            if tie_stop {
                if let Some(&(head, end, len)) = open.get(&key) {
                    if end == onset && head != i {
                        let len = len + dur;
                        if len > notes[head].sounding {
                            notes[head].sounding = len;
                        }
                        if notes[i].tied_from.is_none() {
                            notes[i].tied_from = Some(notes[head].id);
                        }
                        continued = true;
                        if tie_start {
                            open.insert(key, (head, onset + dur, len));
                        } else {
                            open.remove(&key);
                        }
                    }
                }
            }
            if !continued {
                if tie_start {
                    open.insert(key, (i, onset + dur, dur));
                } else {
                    open.remove(&key);
                }
            }
        }
    }
}

/// Flag measures where one hand has two voices sounding at once.
fn check_voices(notes: &[WrittenNote], flag: &mut impl FnMut(Option<usize>, &str)) {
    let mut by: HashMap<(usize, Hand), Vec<&WrittenNote>> = HashMap::new();
    for n in notes.iter().filter(|n| n.pitch.is_some()) {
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
