//! The starter repertoire: public-domain and openly licensed pieces with
//! segments already defined. The library and its MusicXML are compiled into
//! the binary; `repertoire/build.py` makes them from Mutopia sources.

use crate::pipeline::now;
use crate::variants;
use anyhow::{anyhow, bail, Result};
use score::{parse_musicxml, Score, Segment};
use serde::Deserialize;
use serde::Serialize;
use std::sync::OnceLock;

use store::{NewSegment, SegmentRow, Store};

const LIBRARY: &str = include_str!("../../../repertoire/library.json");

/// Every score the library names, by piece id.
const SCORES: &[(&str, &str)] = &[
    (
        "hot-cross-buns",
        include_str!("../../../repertoire/scores/hot-cross-buns.musicxml"),
    ),
    (
        "mary-had-a-little-lamb",
        include_str!("../../../repertoire/scores/mary-had-a-little-lamb.musicxml"),
    ),
    (
        "lightly-row",
        include_str!("../../../repertoire/scores/lightly-row.musicxml"),
    ),
    (
        "go-tell-aunt-rhody",
        include_str!("../../../repertoire/scores/go-tell-aunt-rhody.musicxml"),
    ),
    (
        "ode-to-joy",
        include_str!("../../../repertoire/scores/ode-to-joy.musicxml"),
    ),
    (
        "jingle-bells",
        include_str!("../../../repertoire/scores/jingle-bells.musicxml"),
    ),
    (
        "new-world-largo",
        include_str!("../../../repertoire/scores/new-world-largo.musicxml"),
    ),
    (
        "when-the-saints",
        include_str!("../../../repertoire/scores/when-the-saints.musicxml"),
    ),
    (
        "twinkle-twinkle",
        include_str!("../../../repertoire/scores/twinkle-twinkle.musicxml"),
    ),
    (
        "frere-jacques",
        include_str!("../../../repertoire/scores/frere-jacques.musicxml"),
    ),
    (
        "alle-meine-entchen",
        include_str!("../../../repertoire/scores/alle-meine-entchen.musicxml"),
    ),
    (
        "london-bridge",
        include_str!("../../../repertoire/scores/london-bridge.musicxml"),
    ),
    (
        "oh-susanna",
        include_str!("../../../repertoire/scores/oh-susanna.musicxml"),
    ),
    (
        "au-clair-de-la-lune",
        include_str!("../../../repertoire/scores/au-clair-de-la-lune.musicxml"),
    ),
    (
        "schumann-op68-1",
        include_str!("../../../repertoire/scores/schumann-op68-1.musicxml"),
    ),
    (
        "schumann-op68-2",
        include_str!("../../../repertoire/scores/schumann-op68-2.musicxml"),
    ),
    (
        "schumann-op68-3",
        include_str!("../../../repertoire/scores/schumann-op68-3.musicxml"),
    ),
    (
        "schumann-op68-4",
        include_str!("../../../repertoire/scores/schumann-op68-4.musicxml"),
    ),
    (
        "schumann-op68-5",
        include_str!("../../../repertoire/scores/schumann-op68-5.musicxml"),
    ),
    (
        "schumann-op68-6",
        include_str!("../../../repertoire/scores/schumann-op68-6.musicxml"),
    ),
    (
        "schumann-op68-7",
        include_str!("../../../repertoire/scores/schumann-op68-7.musicxml"),
    ),
    (
        "schumann-op68-8",
        include_str!("../../../repertoire/scores/schumann-op68-8.musicxml"),
    ),
    (
        "schumann-op68-9",
        include_str!("../../../repertoire/scores/schumann-op68-9.musicxml"),
    ),
    (
        "schumann-op68-10",
        include_str!("../../../repertoire/scores/schumann-op68-10.musicxml"),
    ),
    (
        "schumann-op68-11",
        include_str!("../../../repertoire/scores/schumann-op68-11.musicxml"),
    ),
    (
        "schumann-op68-12",
        include_str!("../../../repertoire/scores/schumann-op68-12.musicxml"),
    ),
    (
        "schumann-op68-13",
        include_str!("../../../repertoire/scores/schumann-op68-13.musicxml"),
    ),
    (
        "schumann-op68-14",
        include_str!("../../../repertoire/scores/schumann-op68-14.musicxml"),
    ),
    (
        "schumann-op68-16",
        include_str!("../../../repertoire/scores/schumann-op68-16.musicxml"),
    ),
    (
        "schumann-op68-18",
        include_str!("../../../repertoire/scores/schumann-op68-18.musicxml"),
    ),
    (
        "bartok-for-children-1",
        include_str!("../../../repertoire/scores/bartok-for-children-1.musicxml"),
    ),
    (
        "bartok-for-children-2",
        include_str!("../../../repertoire/scores/bartok-for-children-2.musicxml"),
    ),
    (
        "bartok-for-children-3",
        include_str!("../../../repertoire/scores/bartok-for-children-3.musicxml"),
    ),
    (
        "bartok-for-children-4",
        include_str!("../../../repertoire/scores/bartok-for-children-4.musicxml"),
    ),
    (
        "bartok-for-children-5",
        include_str!("../../../repertoire/scores/bartok-for-children-5.musicxml"),
    ),
    (
        "bartok-for-children-6",
        include_str!("../../../repertoire/scores/bartok-for-children-6.musicxml"),
    ),
    (
        "bartok-for-children-7",
        include_str!("../../../repertoire/scores/bartok-for-children-7.musicxml"),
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
    /// The set it comes from: `Album for the Young op. 68`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collection: Option<String>,
    pub level: u8,
    /// What it is and what it teaches (see [`crate::catalogue::TAGS`]).
    /// Tags read from the score are not written here.
    #[serde(default)]
    pub tags: Vec<String>,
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

impl Piece {
    /// The licence and credit, for a heading: the credit alone when it
    /// already names the licence.
    pub fn credit_line(&self) -> String {
        if self.credit.contains(&self.licence) {
            self.credit.clone()
        } else {
            format!("{} {}", self.licence, self.credit)
        }
    }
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

/// Each piece's id with its score's revision, worked out once: parsing
/// every score takes a while, and the scores are compiled in.
fn revisions() -> Result<&'static [(String, String)]> {
    static INDEX: OnceLock<Vec<(String, String)>> = OnceLock::new();
    if let Some(index) = INDEX.get() {
        return Ok(index);
    }
    let built = library()?
        .iter()
        .map(|p| Ok((p.id.clone(), score_of(p)?.0.revision)))
        .collect::<Result<Vec<_>>>()?;
    Ok(INDEX.get_or_init(|| built))
}

/// The revision of a piece's score.
pub fn revision_of(piece: &Piece) -> Result<String> {
    revisions()?
        .iter()
        .find(|(id, _)| *id == piece.id)
        .map(|(_, rev)| rev.clone())
        .ok_or_else(|| anyhow!("no score built for {}", piece.id))
}

/// The repertoire piece whose score has this revision, if any.
pub fn find(revision: &str) -> Result<Option<Piece>> {
    let Some((id, _)) = revisions()?.iter().find(|(_, rev)| rev == revision) else {
        return Ok(None);
    };
    Ok(library()?.into_iter().find(|p| &p.id == id))
}

pub fn segment_name(piece: &Piece, def: &SegmentDef) -> String {
    match &def.name {
        Some(n) => format!("{}, {n}", piece.title),
        None => format!("{}, bars {}", piece.title, def.bars),
    }
}

/// Whether a piece's score is already in the log.
pub fn is_added(st: &Store, piece: &Piece) -> Result<bool> {
    Ok(!st.find_scores(&revision_of(piece)?)?.is_empty())
}

/// A segment defined (or found already defined) by [`add_piece`].
#[derive(Clone, Debug, Serialize)]
pub struct AddedSegment {
    pub id: i64,
    pub bars: String,
    pub notes: usize,
    /// Its hand and tempo variants (see [`crate::variants`]).
    pub variants: Vec<i64>,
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

/// Store a piece's score and define its segments, then their hand and tempo
/// variants. Adding a piece again reuses what is there.
pub fn add_piece(st: &Store, p: &Piece) -> Result<Vec<AddedSegment>> {
    Ok(add_pieces(st, std::slice::from_ref(p))?.remove(0))
}

/// [`add_piece`] for several pieces. Every piece's segments come before any
/// variants, so in a fresh log the segments are numbered from 1 in library
/// order.
pub fn add_pieces(st: &Store, pieces: &[Piece]) -> Result<Vec<Vec<AddedSegment>>> {
    let mut out = Vec::new();
    let mut made = Vec::new();
    for p in pieces {
        let (score, bases, added) = add_segments(st, p)?;
        out.push(added);
        made.push((score, bases));
    }
    for (added, (score, bases)) in out.iter_mut().zip(&made) {
        for (a, base) in added.iter_mut().zip(bases) {
            a.variants = variants::define_variants(st, score, base)?
                .iter()
                .map(|r| r.id)
                .collect();
        }
    }
    Ok(out)
}

/// Store a piece's score and its segments, without variants.
fn add_segments(st: &Store, p: &Piece) -> Result<(Score, Vec<SegmentRow>, Vec<AddedSegment>)> {
    let (score, xml) = score_of(p)?;
    st.put_score(
        &score.revision,
        &score.title,
        Some(&format!("repertoire/{}.musicxml", p.id)),
        xml,
        &now(),
    )?;
    let mut out = Vec::new();
    let mut bases = Vec::new();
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
                hands: score::Hands::Both,
                tempo_percent: 100,
            },
            &now(),
        )?;
        out.push(AddedSegment {
            id: row.id,
            bars: def.bars.clone(),
            notes: seg.expected_notes(&score).len(),
            variants: Vec::new(),
        });
        bases.push(row);
    }
    Ok((score, bases, out))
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
                for hands in score::Hands::ALL {
                    let one = Segment {
                        hands,
                        ..seg.clone()
                    };
                    assert!(
                        !one.expected_notes(&score).is_empty(),
                        "{} {} {hands}: no notes",
                        p.id,
                        def.bars
                    );
                }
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

#[cfg(test)]
mod add_tests {
    use super::*;
    use score::Hands;

    #[test]
    fn add_piece_numbers_segments_first_then_variants() {
        let st = Store::open_in_memory().unwrap();
        let p = &pick(&["schumann-op68-18".into()], false).unwrap()[0];
        let added = add_piece(&st, p).unwrap();
        let n = p.segments.len() as i64;
        assert_eq!(
            added.iter().map(|a| a.id).collect::<Vec<_>>(),
            (1..=n).collect::<Vec<_>>()
        );
        assert!(added.iter().all(|a| a.variants.len() == 8));
        assert!(added.iter().flat_map(|a| &a.variants).all(|&v| v > n));
        let rows = st.segments().unwrap();
        assert_eq!(rows.len() as i64, n * 9);
        for a in &added {
            let base = st.segment(a.id).unwrap();
            assert!(base.is_base());
            for &v in &a.variants {
                let r = st.segment(v).unwrap();
                assert_eq!(
                    (r.unfolded_start, r.unfolded_end),
                    (base.unfolded_start, base.unfolded_end)
                );
                assert_eq!(
                    r.target_bpm,
                    (p.tempo * r.tempo_percent as f64 / 100.0).round()
                );
            }
            let rh: Vec<_> = a
                .variants
                .iter()
                .map(|&v| st.segment(v).unwrap())
                .filter(|r| r.hands == Hands::Right)
                .map(|r| r.tempo_percent)
                .collect();
            assert_eq!(rh, [100, 80, 60]);
        }
        // Adding it again makes nothing new.
        let again = add_piece(&st, p).unwrap();
        assert_eq!(st.segments().unwrap().len(), rows.len());
        assert_eq!(
            again.iter().map(|a| &a.variants).collect::<Vec<_>>(),
            added.iter().map(|a| &a.variants).collect::<Vec<_>>()
        );
    }
}
