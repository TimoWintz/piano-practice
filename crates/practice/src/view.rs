//! What a window needs to show a segment on its score: the MusicXML to
//! engrave, the bars to highlight, the cue, and a table of written notes so
//! the evaluator's note IDs can be found on the engraved page.

use crate::catalogue::facts;
use crate::cue::{cue, Cue};
use crate::pipeline::load_segment;
use crate::repertoire::{self, Piece};
use anyhow::{anyhow, Result};
use score::{q_to_f64, Hand, Hands, Score, Segment};
use serde::Serialize;
use store::Store;
use ts_rs::TS;

/// One written note head with a pitch, keyed the way an engraver sees it.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct NoteEntry {
    /// The evaluator's `NoteId`.
    pub id: u32,
    /// Index of its `<note>` element among all of the MusicXML's `<note>`
    /// elements: the window tags each element with it before engraving, so
    /// the note is found exactly, chords, grace notes and cross-staff notes
    /// around it notwithstanding.
    pub element: u32,
    /// Written measure index: the engraving's measures in document order.
    pub measure: usize,
    /// Written bar label (`measure@n` in the engraving).
    pub bar: String,
    /// Staff number across all parts, from 1 (`staff@n` in the engraving).
    pub staff: u32,
    /// Offset from the start of the bar, in quarter notes.
    pub onset_q: f64,
    /// 1-based beat in the bar's time signature.
    pub beat: f64,
    pub pitch: u8,
    pub hand: Hand,
    /// Continues a tie on every visit: drawn, but never a new attack.
    pub tied: bool,
    /// In a part the player does not play (a duet's other player, a
    /// teacher's accompaniment): drawn, never expected.
    pub accompaniment: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
pub struct BarInfo {
    pub label: String,
    pub beats: u32,
    pub beat_type: u32,
    /// Written length in quarter notes.
    pub length_q: f64,
}

/// A written bar of the segment and the passes over it the segment plays.
#[derive(Clone, Debug, Serialize, TS)]
pub struct SegmentBar {
    pub bar: String,
    /// Written measure index.
    pub measure: usize,
    pub passes: Vec<u32>,
}

#[derive(Clone, Debug, Serialize, TS)]
pub struct SegmentView {
    pub segment_id: i64,
    pub name: String,
    pub title: String,
    /// `bars 5–8, first time`
    pub description: String,
    pub spec: String,
    pub target_bpm: f64,
    /// The hands the segment asks for; the other hand's notes are not
    /// expected.
    pub hands: Hands,
    /// Tempo as a share of the base segment's target, in percent.
    pub tempo_percent: u32,
    /// First and last unfolded measure: a segment's variants share them.
    pub unfolded_start: usize,
    pub unfolded_end: usize,
    pub xml: String,
    /// Written bars of the segment in playing order, each once.
    pub bars: Vec<SegmentBar>,
    pub cue: Cue,
    pub notes: Vec<NoteEntry>,
    /// Every written bar of the score, in document order.
    pub score_bars: Vec<BarInfo>,
    /// Written measure index of each unfolded measure (a finding's
    /// `unfolded_measure` indexes this).
    pub unfolded: Vec<usize>,
    pub pdf_url: Option<String>,
    pub credit: Option<String>,
}

pub fn note_table(score: &Score) -> Vec<NoteEntry> {
    let parts = score
        .notes
        .iter()
        .map(|n| n.part + 1)
        .max()
        .unwrap_or(0)
        .max(score.parts.len());
    // Staves before each part, so staff numbers run across parts as the
    // engraving numbers them: by the staves a part declares, even one it
    // leaves empty.
    let mut offset = vec![0u32; parts + 1];
    for p in 0..parts {
        let declared = score.parts.get(p).map_or(1, |i| i.staves);
        let used = score
            .notes
            .iter()
            .filter(|n| n.part == p)
            .map(|n| n.staff)
            .max()
            .unwrap_or(1);
        offset[p + 1] = offset[p] + declared.max(used);
    }
    score
        .notes
        .iter()
        .filter_map(|n| {
            let pitch = n.pitch?;
            let m = &score.measures[n.measure];
            Some(NoteEntry {
                id: n.id.0,
                element: n.element,
                measure: n.measure,
                bar: m.number.clone(),
                staff: offset[n.part] + n.staff,
                onset_q: q_to_f64(n.offset),
                beat: q_to_f64(n.offset / m.time.beat_len()) + 1.0,
                pitch,
                hand: n.hand,
                tied: score.continues_tie(n.id),
                accompaniment: n.accompaniment,
            })
        })
        .collect()
}

/// The written bars a segment plays, in playing order, each once.
fn segment_bars(score: &Score, segment: &Segment) -> Vec<SegmentBar> {
    let mut bars: Vec<SegmentBar> = Vec::new();
    for u in segment.start..=segment.end {
        let um = score.unfolded[u];
        match bars.iter_mut().find(|b| b.measure == um.measure) {
            Some(b) => b.passes.push(um.pass),
            None => bars.push(SegmentBar {
                bar: score.measure_label(um.measure).to_string(),
                measure: um.measure,
                passes: vec![um.pass],
            }),
        }
    }
    bars
}

fn score_bars(score: &Score) -> Vec<BarInfo> {
    score
        .measures
        .iter()
        .map(|m| BarInfo {
            label: m.number.clone(),
            beats: m.time.beats,
            beat_type: m.time.beat_type,
            length_q: q_to_f64(m.duration),
        })
        .collect()
}

/// Whether two scores have the same notes, bars and repeats: they differ at
/// most in how they are written, such as a note's spelling.
pub fn same_notes(a: &Score, b: &Score) -> bool {
    note_table(a) == note_table(b)
        && score_bars(a) == score_bars(b)
        && a.unfolded.len() == b.unfolded.len()
        && a.unfolded
            .iter()
            .zip(&b.unfolded)
            .all(|(x, y)| x.measure == y.measure)
}

/// The MusicXML to draw for a stored score. A repertoire piece added under an
/// earlier revision is drawn from its current score when that has the same
/// notes, so a corrected spelling shows on a piece already added; the stored
/// score, which takes are graded against, is unchanged.
fn shown_xml(st: &Store, revision: &str, stored: &Score, piece: Option<&Piece>) -> Result<String> {
    // Only a piece added under an earlier revision needs its current score
    // read; the revision is known without reading it.
    if let Some(p) = piece.filter(|p| repertoire::revision_of(p).is_ok_and(|r| r != revision)) {
        let (current, xml) = repertoire::score_of(p)?;
        if same_notes(stored, &current) {
            return Ok(xml);
        }
    }
    st.score_xml(revision)
}

pub fn segment_view(st: &Store, id: i64) -> Result<SegmentView> {
    let l = load_segment(st, id)?;
    let score = &l.score;
    let piece = repertoire::find(&l.row.score_revision)?;
    Ok(SegmentView {
        segment_id: l.row.id,
        name: l.row.name.clone(),
        title: score.title.clone(),
        description: l.segment.describe(score),
        spec: l.row.spec.clone(),
        target_bpm: l.row.target_bpm,
        hands: l.row.hands,
        tempo_percent: l.row.tempo_percent,
        unfolded_start: l.row.unfolded_start,
        unfolded_end: l.row.unfolded_end,
        xml: shown_xml(st, &l.row.score_revision, score, piece.as_ref())?,
        bars: segment_bars(score, &l.segment),
        cue: cue(&l, l.row.target_bpm, 1),
        notes: note_table(&l.score),
        score_bars: score_bars(score),
        unfolded: score.unfolded.iter().map(|u| u.measure).collect(),
        pdf_url: piece.as_ref().and_then(|p| p.pdf_url.clone()),
        credit: piece.map(|p| p.credit_line()),
    })
}

/// A segment a repertoire piece would bring.
#[derive(Clone, Debug, Serialize, TS)]
pub struct PreviewSegment {
    /// `5-8`, or `all`
    pub spec: String,
    pub name: String,
    /// `bars 5–8, first time`
    pub description: String,
    /// Notes to play, both hands.
    pub notes: usize,
    pub bars: Vec<SegmentBar>,
}

/// A repertoire piece as it would be added, read from the library and
/// its built score without touching the log: what the window shows before
/// the player adds it.
#[derive(Clone, Debug, Serialize, TS)]
pub struct PieceView {
    pub piece_id: String,
    pub title: String,
    pub composer: String,
    pub collection: Option<String>,
    pub level: u8,
    pub tags: Vec<String>,
    /// Target tempo of the whole piece, quarter notes per minute.
    pub tempo: f64,
    /// Time signatures in order of appearance.
    pub time: String,
    pub xml: String,
    pub notes: Vec<NoteEntry>,
    pub score_bars: Vec<BarInfo>,
    pub segments: Vec<PreviewSegment>,
    pub pdf_url: Option<String>,
    pub credit: String,
}

pub fn piece_view(piece_id: &str) -> Result<PieceView> {
    let piece = repertoire::library()?
        .into_iter()
        .find(|p| p.id == piece_id)
        .ok_or_else(|| anyhow!("no piece {piece_id:?} in the repertoire"))?;
    let (score, xml) = repertoire::score_of(&piece)?;
    let segments = piece
        .segments
        .iter()
        .map(|def| {
            let seg = Segment::resolve(&score, &def.bars)?;
            Ok(PreviewSegment {
                spec: def.bars.clone(),
                name: repertoire::segment_name(&piece, def),
                description: seg.describe(&score),
                notes: seg.expected_notes(&score).len(),
                bars: segment_bars(&score, &seg),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let f = facts(&piece, &score);
    Ok(PieceView {
        piece_id: piece.id.clone(),
        title: piece.title.clone(),
        composer: piece.composer.clone(),
        collection: piece.collection.clone(),
        level: piece.level,
        tags: f.tags,
        tempo: piece.tempo,
        time: f.time,
        xml,
        notes: note_table(&score),
        score_bars: score_bars(&score),
        segments,
        pdf_url: piece.pdf_url.clone(),
        credit: piece.credit_line(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_lists_the_segment_bars_once_with_their_passes() {
        let st = Store::open_in_memory().unwrap();
        let p = repertoire::pick(&["schumann-op68-18".into()], false).unwrap();
        let segs = repertoire::add_piece(&st, &p[0]).unwrap();
        let five_to_eight = segs.iter().find(|s| s.bars == "5-8").unwrap();
        let v = segment_view(&st, five_to_eight.id).unwrap();
        let bars: Vec<&str> = v.bars.iter().map(|b| b.bar.as_str()).collect();
        assert_eq!(bars, ["5", "6", "7", "8"]);
        assert!(v.bars.iter().all(|b| b.passes == [1]));
        assert_eq!(v.description, "bars 5–8, first time");
        assert!(v
            .pdf_url
            .unwrap()
            .contains("schumann-op68-18-moissonneurs-a4.pdf"));
        assert!(v.cue.lines()[2].starts_with("First notes at bar 5 beat 1"));

        // The whole piece: 36 written bars, the repeated ones (1-8) with two
        // passes.
        let all = segs.iter().find(|s| s.bars == "all").unwrap();
        let v = segment_view(&st, all.id).unwrap();
        assert_eq!(v.bars.len(), 36);
        assert!(v.bars[..8].iter().all(|b| b.passes == [1, 2]));
        assert!(v.bars[8..].iter().all(|b| b.passes == [1]));
        assert_eq!(v.score_bars.len(), 36);
    }

    #[test]
    fn note_table_numbers_staves_and_beats() {
        let xml = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../repertoire/scores/schumann-op68-18.musicxml"
        ))
        .unwrap();
        let t = note_table(&score::parse_musicxml(&xml).unwrap());
        assert!(t.iter().any(|n| n.staff == 1) && t.iter().any(|n| n.staff == 2));
        assert!(t.iter().all(|n| n.staff <= 2));
        let first_rh = t.iter().find(|n| n.staff == 1).unwrap();
        assert_eq!((first_rh.bar.as_str(), first_rh.beat), ("1", 1.0));
        assert_eq!(first_rh.hand, Hand::Right);
    }

    #[test]
    fn note_table_counts_a_parts_declared_staves_even_if_one_is_empty() {
        // The primo declares two staves but writes only in the upper one:
        // the secondo's staves are still 3 and 4 in the engraving.
        let part = |id: &str, notes: &str| {
            format!(
                r#"<part id="{id}"><measure number="1"><attributes><divisions>1</divisions><staves>2</staves></attributes>{notes}</measure></part>"#
            )
        };
        let note = |step: &str, octave: u8, staff: u32| {
            format!(
                "<note><pitch><step>{step}</step><octave>{octave}</octave></pitch><duration>4</duration><staff>{staff}</staff></note>"
            )
        };
        let xml = format!(
            r#"<?xml version="1.0"?><score-partwise><part-list><score-part id="P1"><part-name>Primo</part-name></score-part><score-part id="P2"><part-name>Secondo</part-name></score-part></part-list>{}{}</score-partwise>"#,
            part("P1", &note("C", 5, 1)),
            part(
                "P2",
                &format!(
                    "{}<backup><duration>4</duration></backup>{}",
                    note("G", 3, 1),
                    note("C", 2, 2)
                )
            )
        );
        let t = note_table(&score::parse_musicxml(&xml).unwrap());
        let staves: Vec<_> = t.iter().map(|n| (n.staff, n.accompaniment)).collect();
        assert_eq!(staves, [(1, false), (3, true), (4, true)]);
    }

    /// The desktop app's note-mapping test reads these tables; this keeps
    /// them in step with the score reader. Run with `--ignored` to rewrite.
    fn note_table_fixtures() -> Vec<(std::path::PathBuf, String)> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let out = root.join("apps/desktop/test/notetables");
        let mut files = Vec::new();
        for dir in [
            "repertoire/scores",
            "corpus/scores",
            "apps/desktop/test/scores",
        ] {
            let mut paths: Vec<_> = std::fs::read_dir(root.join(dir))
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| p.extension().is_some_and(|x| x == "musicxml"))
                .collect();
            paths.sort();
            for p in paths {
                let xml = std::fs::read_to_string(&p).unwrap();
                let table = note_table(&score::parse_musicxml(&xml).unwrap());
                let name = p.file_stem().unwrap().to_string_lossy().to_string();
                let json = serde_json::to_string_pretty(&serde_json::json!({
                    "score": format!("{dir}/{name}.musicxml"),
                    "notes": table,
                }))
                .unwrap()
                    + "\n";
                files.push((out.join(format!("{name}.json")), json));
            }
        }
        files
    }

    #[test]
    fn note_table_fixtures_are_current() {
        for (path, json) in note_table_fixtures() {
            let have = std::fs::read_to_string(&path).unwrap_or_default();
            assert!(
                have == json,
                "{} is stale; run `cargo test -p practice -- --ignored write_note_table_fixtures`",
                path.display()
            );
        }
    }

    #[test]
    #[ignore]
    fn write_note_table_fixtures() {
        for (path, json) in note_table_fixtures() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, json).unwrap();
        }
    }

    #[test]
    fn a_piece_is_shown_before_it_is_added() {
        let v = piece_view("schumann-op68-18").unwrap();
        assert_eq!(
            v.title,
            "The Reaper's Song, Album for the Young op. 68 no. 18"
        );
        assert_eq!(v.score_bars.len(), 36);
        assert!(!v.notes.is_empty());
        assert!(v.xml.contains("<score-partwise"));
        let five_to_eight = v.segments.iter().find(|s| s.spec == "5-8").unwrap();
        assert_eq!(five_to_eight.description, "bars 5–8, first time");
        let bars: Vec<&str> = five_to_eight.bars.iter().map(|b| b.bar.as_str()).collect();
        assert_eq!(bars, ["5", "6", "7", "8"]);
        let all = v.segments.iter().find(|s| s.spec == "all").unwrap();
        assert_eq!(all.bars.len(), 36);

        // The same segments, and notes, as adding the piece defines.
        let st = Store::open_in_memory().unwrap();
        let p = repertoire::pick(&["schumann-op68-18".into()], false).unwrap();
        let added = repertoire::add_piece(&st, &p[0]).unwrap();
        let specs: Vec<(&str, usize)> = added.iter().map(|a| (a.bars.as_str(), a.notes)).collect();
        let shown: Vec<(&str, usize)> = v
            .segments
            .iter()
            .map(|s| (s.spec.as_str(), s.notes))
            .collect();
        assert_eq!(shown, specs);

        assert!(piece_view("no-such-piece").is_err());
    }
}
