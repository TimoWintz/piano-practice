//! The starter repertoire: public-domain and openly licensed pieces with
//! segments already defined. The library and its MusicXML are compiled into
//! the binary; `repertoire/build.py` makes them from Mutopia sources.

use crate::pipeline::now;
use anyhow::{anyhow, bail, Result};
use score::{parse_musicxml, Score, Segment};
use serde::Deserialize;
use serde::Serialize;

use store::{NewSegment, Store};

const LIBRARY: &str = include_str!("../../../repertoire/library.json");

/// Every score the library names, by piece id.
const SCORES: &[(&str, &str)] = &[
    (
        "diabelli-op149-1",
        include_str!("../../../repertoire/scores/diabelli-op149-1.musicxml"),
    ),
    (
        "diabelli-op149-2",
        include_str!("../../../repertoire/scores/diabelli-op149-2.musicxml"),
    ),
    (
        "diabelli-op149-3",
        include_str!("../../../repertoire/scores/diabelli-op149-3.musicxml"),
    ),
    (
        "bach-anh114",
        include_str!("../../../repertoire/scores/bach-anh114.musicxml"),
    ),
    (
        "bach-anh115",
        include_str!("../../../repertoire/scores/bach-anh115.musicxml"),
    ),
    (
        "bach-anh116",
        include_str!("../../../repertoire/scores/bach-anh116.musicxml"),
    ),
    (
        "schumann-op68-1",
        include_str!("../../../repertoire/scores/schumann-op68-1.musicxml"),
    ),
    (
        "schumann-op68-2",
        include_str!("../../../repertoire/scores/schumann-op68-2.musicxml"),
    ),
];

#[derive(Deserialize)]
struct Library {
    pieces: Vec<Piece>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Piece {
    pub id: String,
    pub title: String,
    pub composer: String,
    pub level: u8,
    /// Target tempo of its segments, in quarter notes per minute.
    pub tempo: f64,
    pub licence: String,
    pub credit: String,
    #[serde(default)]
    pub pdf_url: Option<String>,
    pub segments: Vec<SegmentDef>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct SegmentDef {
    pub bars: String,
    #[serde(default)]
    pub name: Option<String>,
}

pub fn library() -> Result<Vec<Piece>> {
    Ok(serde_json::from_str::<Library>(LIBRARY)?.pieces)
}

pub fn score_of(piece: &Piece) -> Result<(Score, &'static str)> {
    let xml = SCORES
        .iter()
        .find(|(id, _)| *id == piece.id)
        .map(|(_, x)| *x)
        .ok_or_else(|| anyhow!("no score built for {}", piece.id))?;
    Ok((parse_musicxml(xml)?, xml))
}

/// The repertoire piece whose score has this revision, if any.
pub fn find(revision: &str) -> Result<Option<Piece>> {
    for p in library()? {
        if score_of(&p)?.0.revision == revision {
            return Ok(Some(p));
        }
    }
    Ok(None)
}

pub fn segment_name(piece: &Piece, def: &SegmentDef) -> String {
    match &def.name {
        Some(n) => format!("{}, {n}", piece.title),
        None => format!("{}, bars {}", piece.title, def.bars),
    }
}

/// Whether a piece's score is already in the log.
pub fn is_added(st: &Store, piece: &Piece) -> Result<bool> {
    let (score, _) = score_of(piece)?;
    Ok(!st.find_scores(&score.revision)?.is_empty())
}

/// A segment defined (or found already defined) by [`add_piece`].
#[derive(Clone, Debug, Serialize)]
pub struct AddedSegment {
    pub id: i64,
    pub bars: String,
    pub notes: usize,
}

/// Pieces by id, refusing unknown ids.
pub fn pick(ids: &[String], all: bool) -> Result<Vec<Piece>> {
    let lib = library()?;
    if ids.is_empty() && !all {
        bail!("name the pieces to add, or add all of them");
    }
    for id in ids {
        if !lib.iter().any(|p| &p.id == id) {
            bail!("no piece {id:?} in the repertoire");
        }
    }
    Ok(lib
        .into_iter()
        .filter(|p| all || ids.contains(&p.id))
        .collect())
}

/// Store a piece's score and define its segments. Adding a piece again
/// reuses what is there.
pub fn add_piece(st: &Store, p: &Piece) -> Result<Vec<AddedSegment>> {
    let (score, xml) = score_of(p)?;
    st.put_score(
        &score.revision,
        &score.title,
        Some(&format!("repertoire/{}.musicxml", p.id)),
        xml,
        &now(),
    )?;
    let mut out = Vec::new();
    for def in &p.segments {
        let seg = Segment::resolve(&score, &def.bars)?;
        if !seg.unsupported(&score).is_empty() {
            bail!(
                "{} bars {} contain unsupported notation; the library is inconsistent",
                p.id,
                def.bars
            );
        }
        let name = segment_name(p, def);
        let (row, _) = st.put_segment(
            &NewSegment {
                score_revision: &score.revision,
                name: &name,
                spec: &def.bars,
                unfolded_start: seg.start,
                unfolded_end: seg.end,
                target_bpm: p.tempo,
            },
            &now(),
        )?;
        out.push(AddedSegment {
            id: row.id,
            bars: def.bars.clone(),
            notes: seg.expected_notes(&score).len(),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_piece_has_a_score_and_usable_segments() {
        let lib = library().unwrap();
        assert_eq!(lib.len(), SCORES.len(), "library.json and SCORES disagree");
        for p in &lib {
            let (score, _) = score_of(p).unwrap();
            assert!(
                score.unsupported.is_empty(),
                "{}: {:?}",
                p.id,
                score.unsupported
            );
            assert!(p.tempo > 0.0 && (1..=5).contains(&p.level));
            for def in &p.segments {
                let seg = Segment::resolve(&score, &def.bars)
                    .unwrap_or_else(|e| panic!("{} {}: {e}", p.id, def.bars));
                assert!(
                    !seg.expected_notes(&score).is_empty(),
                    "{} {}",
                    p.id,
                    def.bars
                );
                if def.bars != "all" {
                    // Phrases are played once, even inside repeats.
                    let bars = seg.end - seg.start + 1;
                    assert!(
                        (2..=8).contains(&bars),
                        "{} {}: {bars} bars",
                        p.id,
                        def.bars
                    );
                }
            }
        }
    }
}
