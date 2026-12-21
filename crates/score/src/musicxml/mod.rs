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

mod hands;
mod measures;
mod read;

use crate::unfold::unfold;
use crate::{GraceNote, OccurrenceId, Score, TiedOccurrence, Unsupported, PARSER_VERSION};
use anyhow::{anyhow, bail, Context, Result};
use hands::Players;
use read::Reading;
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

/// Notation the evaluator does not model, each listed once.
#[derive(Default)]
struct Flags {
    list: Vec<Unsupported>,
    seen: BTreeSet<(Option<usize>, String)>,
}

impl Flags {
    fn add(&mut self, measure: Option<usize>, what: &str) {
        if self.seen.insert((measure, what.to_string())) {
            self.list.push(Unsupported {
                measure,
                what: what.to_string(),
            });
        }
    }

    /// The list, by measure.
    fn into_sorted(self) -> Vec<Unsupported> {
        let mut list = self.list;
        list.sort_by(|a, b| a.measure.cmp(&b.measure).then(a.what.cmp(&b.what)));
        list
    }
}

/// Read MusicXML text with the current [`PARSER_VERSION`].
pub fn parse_musicxml(xml: &str) -> Result<Score> {
    parse_musicxml_as(xml, PARSER_VERSION)
}

/// Read MusicXML text numbering notes as parser `version` did, for a segment
/// stored under it (see the crate docs).
///
/// It reads in phases: every part's measures in document order
/// (`read`); then each measure's time signature, length and repeat count
/// (`measures`); then who plays which part and with which hand
/// (`hands`).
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

    let parts: Vec<Node> = root.children().filter(|c| c.has_tag_name("part")).collect();
    if parts.is_empty() {
        bail!("the score has no parts");
    }

    let mut read = Reading::new(version);
    for (pi, part) in parts.iter().enumerate() {
        read.part(pi, *part)?;
    }
    let Reading {
        mut flags,
        part_flags,
        graces,
        mut measures,
        time_declared,
        time_changed,
        content_len,
        mut notes,
        note_clefs,
        mut tempos,
        part_staves,
        ..
    } = read;

    if version >= 3 {
        measures::carry_time_signatures(&mut measures, &time_declared, &time_changed);
    }
    measures::set_lengths(&mut measures, &content_len);
    measures::fill_repeat_counts(&mut measures);

    let names = part_names(root, &parts);
    let players = Players::new(&names, part_staves);
    for &(part, measure, what) in &part_flags {
        if !players.accompaniment(part) {
            flags.add(Some(measure), what);
        }
    }
    if players.too_many_staves() {
        flags.add(None, "more than two staves in a part");
    }
    for (n, clef) in notes.iter_mut().zip(&note_clefs) {
        n.accompaniment = players.accompaniment(n.part);
        n.hand = players.hand(n, clef.as_deref());
    }
    hands::check_voices(&notes, &mut flags);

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

    let mut score = Score {
        revision,
        parser_version: version,
        title: title(root),
        tempo_bpm: tempos.first().map(|t| t.bpm),
        tempos,
        parts: players.parts(names),
        measures,
        notes,
        unsupported: flags.into_sorted(),
        unfolded,
        unfolded_start,
        ties: Vec::new(),
        grace_notes: graces
            .into_iter()
            .filter(|&(part, _, _)| !players.accompaniment(part))
            .map(|(_, measure, pitch)| GraceNote { measure, pitch })
            .collect(),
        index: Default::default(),
    };
    score.ties = all_ties(&score);
    Ok(score)
}

/// The work's title, its movement's, or the first credit's words.
fn title(root: Node) -> String {
    child(root, "work")
        .and_then(|w| child_text(w, "work-title"))
        .or_else(|| child_text(root, "movement-title"))
        .or_else(|| {
            root.children()
                .filter(|c| c.has_tag_name("credit"))
                .find_map(|c| child_text(c, "credit-words"))
        })
        .filter(|s| !s.is_empty())
        .unwrap_or("Untitled")
        .to_string()
}

/// Each part's name in the part list, trimmed; empty where it has none.
fn part_names(root: Node, parts: &[Node]) -> Vec<String> {
    let listed: HashMap<&str, &str> = child(root, "part-list")
        .into_iter()
        .flat_map(|l| l.children().filter(|c| c.has_tag_name("score-part")))
        .filter_map(|p| Some((p.attribute("id")?, child_text(p, "part-name").unwrap_or(""))))
        .collect();
    parts
        .iter()
        .map(|p| {
            p.attribute("id")
                .and_then(|id| listed.get(id))
                .map_or_else(String::new, |n| n.trim().to_string())
        })
        .collect()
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
