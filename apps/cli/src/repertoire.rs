//! The starter repertoire: public-domain and openly licensed pieces with
//! segments already defined. The library and its MusicXML are compiled into
//! the binary; `repertoire/build.py` makes them from Mutopia sources.

use crate::pipeline::now;
use anyhow::{anyhow, bail, Result};
use score::{parse_musicxml, Score, Segment};
use serde::Deserialize;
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

#[derive(Deserialize)]
pub(crate) struct Piece {
    id: String,
    title: String,
    composer: String,
    level: u8,
    tempo: f64,
    pub(crate) licence: String,
    pub(crate) credit: String,
    #[serde(default)]
    pub(crate) pdf_url: Option<String>,
    segments: Vec<SegmentDef>,
}

#[derive(Deserialize)]
struct SegmentDef {
    bars: String,
    #[serde(default)]
    name: Option<String>,
}

fn library() -> Result<Vec<Piece>> {
    Ok(serde_json::from_str::<Library>(LIBRARY)?.pieces)
}

fn score_of(piece: &Piece) -> Result<(Score, &'static str)> {
    let xml = SCORES
        .iter()
        .find(|(id, _)| *id == piece.id)
        .map(|(_, x)| *x)
        .ok_or_else(|| anyhow!("no score built for {}", piece.id))?;
    Ok((parse_musicxml(xml)?, xml))
}

/// The repertoire piece whose score has this revision, if any.
pub(crate) fn find(revision: &str) -> Result<Option<Piece>> {
    for p in library()? {
        if score_of(&p)?.0.revision == revision {
            return Ok(Some(p));
        }
    }
    Ok(None)
}

fn segment_name(piece: &Piece, def: &SegmentDef) -> String {
    match &def.name {
        Some(n) => format!("{}, {n}", piece.title),
        None => format!("{}, bars {}", piece.title, def.bars),
    }
}

pub fn list(st: &Store) -> Result<()> {
    println!(
        "{:<18} {:>5}  {:>4}  {:>8}  {:<14} piece",
        "id", "level", "bars", "segments", "licence"
    );
    for p in library()? {
        let (score, _) = score_of(&p)?;
        let added = !st.find_scores(&score.revision)?.is_empty();
        println!(
            "{:<18} {:>5}  {:>4}  {:>8}  {:<14} {} — {}{}",
            p.id,
            p.level,
            score.measures.len(),
            p.segments.len(),
            p.licence,
            p.title,
            p.composer,
            if added { "  (added)" } else { "" }
        );
    }
    println!("\nAdd a piece and its segments with `piano repertoire add ID`, or all of them with `--all`.");
    Ok(())
}

pub fn add(st: &Store, ids: &[String], all: bool) -> Result<()> {
    let lib = library()?;
    if ids.is_empty() && !all {
        bail!("name the pieces to add (see `piano repertoire list`), or pass --all");
    }
    for id in ids {
        if !lib.iter().any(|p| &p.id == id) {
            bail!("no piece {id:?} in the repertoire; see `piano repertoire list`");
        }
    }
    for p in lib.iter().filter(|p| all || ids.contains(&p.id)) {
        let (score, xml) = score_of(p)?;
        st.put_score(
            &score.revision,
            &score.title,
            Some(&format!("repertoire/{}.musicxml", p.id)),
            xml,
            &now(),
        )?;
        println!("{} — {} (target {} bpm)", p.title, p.composer, p.tempo);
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
            println!(
                "  segment {:>4}  {:<12} {} notes",
                row.id,
                def.bars,
                seg.expected_notes(&score).len()
            );
        }
    }
    println!("\nSee a segment's score with `piano score SEGMENT`; record it with `piano record SEGMENT --cold --label`.");
    Ok(())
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
