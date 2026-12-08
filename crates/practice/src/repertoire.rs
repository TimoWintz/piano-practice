//! The starter repertoire: public-domain and openly licensed pieces with
//! segments already defined. The library and its MusicXML are compiled into
//! the binary; `repertoire/build.py` makes them from Mutopia sources.
//!
//! A score can be rebuilt after players have added its piece: a later build
//! may spell a note differently. Its revision then changes, and the log keeps
//! the score the player added, with the segments and takes made on it.
//! `repertoire/revisions.json` lists each piece's earlier revisions, so that
//! a piece added under one of them is still known as that piece and still
//! counts as added.

use crate::pipeline::now;
use crate::variants;
use anyhow::{anyhow, bail, Result};
use score::{parse_musicxml, Score, Segment};
use serde::Deserialize;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::OnceLock;

use store::{ItemType, NewSegment, SegmentRow, Setting, SettingSource, Store};

const LIBRARY: &str = include_str!("../../../repertoire/library.json");
const REVISIONS: &str = include_str!("../../../repertoire/revisions.json");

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

/// Each piece's earlier revisions, oldest first.
fn earlier() -> Result<&'static HashMap<String, Vec<String>>> {
    #[derive(Deserialize)]
    struct Revisions {
        earlier: HashMap<String, Vec<String>>,
    }
    static EARLIER: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
    if let Some(e) = EARLIER.get() {
        return Ok(e);
    }
    let read = serde_json::from_str::<Revisions>(REVISIONS)?.earlier;
    Ok(EARLIER.get_or_init(|| read))
}

/// Every revision a piece's score has had: the current one, then the
/// earlier ones from the latest back.
pub fn revisions_of(piece: &Piece) -> Result<Vec<String>> {
    let mut all = vec![revision_of(piece)?];
    if let Some(e) = earlier()?.get(&piece.id) {
        all.extend(e.iter().rev().cloned());
    }
    Ok(all)
}

/// The repertoire piece whose score has, or once had, this revision.
pub fn find(revision: &str) -> Result<Option<Piece>> {
    let id = match revisions()?.iter().find(|(_, rev)| rev == revision) {
        Some((id, _)) => id,
        None => match earlier()?
            .iter()
            .find(|(_, revs)| revs.iter().any(|r| r == revision))
        {
            Some((id, _)) => id,
            None => return Ok(None),
        },
    };
    Ok(library()?.into_iter().find(|p| &p.id == id))
}

pub fn segment_name(piece: &Piece, def: &SegmentDef) -> String {
    match &def.name {
        Some(n) => format!("{}, {n}", piece.title),
        None => format!("{}, bars {}", piece.title, def.bars),
    }
}

/// The revision under which the log holds a piece, if it was added: the
/// current one, or else the latest earlier one there.
pub fn added_revision(st: &Store, piece: &Piece) -> Result<Option<String>> {
    for rev in revisions_of(piece)? {
        if st.piece(&rev)?.is_some() {
            return Ok(Some(rev));
        }
    }
    Ok(None)
}

/// Whether a piece, under its current score or an earlier one, is in the
/// player's library.
pub fn is_added(st: &Store, piece: &Piece) -> Result<bool> {
    Ok(added_revision(st, piece)?.is_some())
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
        update_settings(st, p)?;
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

/// Store a piece's score and its segments, without variants. A piece added
/// under an earlier revision keeps it: its segments are defined there, with
/// the player's takes, rather than on a second copy of the piece.
fn add_segments(st: &Store, p: &Piece) -> Result<(Score, Vec<SegmentRow>, Vec<AddedSegment>)> {
    let (current, xml) = score_of(p)?;
    let score = match added_revision(st, p)? {
        Some(rev) if rev != current.revision => parse_musicxml(&st.score_xml(&rev)?)?,
        _ => {
            st.put_score(
                &current.revision,
                &current.title,
                Some(&format!("repertoire/{}.musicxml", p.id)),
                xml,
                &now(),
            )?;
            current
        }
    };
    st.put_piece(&score.revision, &now())?;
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
                item_type: ItemType::Segment,
                parent_id: None,
                score_revision: &score.revision,
                name: &name,
                spec: &def.bars,
                unfolded_start: seg.start,
                unfolded_end: seg.end,
                target_bpm: p.tempo,
                hands: score::Hands::Both,
                tempo_percent: 100,
                parser_version: score.parser_version,
                unfolded_bars: Some(&seg.bars_key(&score)),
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

/// Bring the segments of an added piece up to date with the library: a
/// later build may give a segment another name or the piece another tempo.
/// What the player set themselves is kept. Returns how many settings
/// changed.
pub fn update_settings(st: &Store, p: &Piece) -> Result<usize> {
    let Some(rev) = added_revision(st, p)? else {
        return Ok(0);
    };
    update_settings_on(st, p, &rev, &st.segments()?)
}

/// [`update_settings`] for a piece added under `rev`, with every segment in
/// the log already read.
fn update_settings_on(st: &Store, p: &Piece, rev: &str, all: &[SegmentRow]) -> Result<usize> {
    let rows: Vec<&SegmentRow> = all
        .iter()
        .filter(|r| r.score_revision == rev && r.is_base() && r.item_type == ItemType::Segment)
        .collect();
    if rows.is_empty() {
        return Ok(0);
    }
    let score = parse_musicxml(&st.score_xml(rev)?)?;
    let mut changed = 0;
    for def in &p.segments {
        let Ok(seg) = Segment::resolve(&score, &def.bars) else {
            continue;
        };
        let Some(row) = rows
            .iter()
            .find(|r| (r.unfolded_start, r.unfolded_end) == (seg.start, seg.end))
        else {
            continue;
        };
        let wanted = [
            Setting::Name(segment_name(p, def)),
            Setting::TargetBpm(p.tempo),
        ];
        for setting in wanted {
            let same = match &setting {
                Setting::Name(n) => *n == row.name,
                Setting::TargetBpm(t) => *t == row.target_bpm,
                Setting::Archived(_) => true,
            };
            let by_player = st.setting_source(row.id, setting.field())?.as_deref()
                == Some(SettingSource::Player.as_str());
            if !same && !by_player {
                st.set_item(row.id, &setting, SettingSource::Repertoire, &now())?;
                changed += 1;
            }
        }
    }
    Ok(changed)
}

/// [`update_settings`] for every repertoire piece in the library. The
/// desktop app runs it on every start, so the log is read once.
pub fn update_all_settings(st: &Store) -> Result<usize> {
    let added: std::collections::HashSet<String> =
        st.pieces()?.into_iter().map(|p| p.score_revision).collect();
    let all = st.segments()?;
    let mut changed = 0;
    for p in library()? {
        if let Some(rev) = revisions_of(&p)?.into_iter().find(|r| added.contains(r)) {
            changed += update_settings_on(st, &p, &rev, &all)?;
        }
    }
    Ok(changed)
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
        assert!(rows.iter().all(|r| !r.archived));
        assert!(is_added(&st, p).unwrap());
        // Adding it again makes nothing new.
        let again = add_piece(&st, p).unwrap();
        assert_eq!(st.segments().unwrap().len(), rows.len());
        assert_eq!(
            again.iter().map(|a| &a.variants).collect::<Vec<_>>(),
            added.iter().map(|a| &a.variants).collect::<Vec<_>>()
        );
    }
}

#[cfg(test)]
mod settings_tests {
    use super::*;

    #[test]
    fn library_updates_reach_segments_the_player_did_not_change() {
        let st = Store::open_in_memory().unwrap();
        let p = &pick(&["schumann-op68-18".into()], false).unwrap()[0];
        let added = add_piece(&st, p).unwrap();
        let (a, b) = (added[0].id, added[1].id);
        assert_eq!(update_settings(&st, p).unwrap(), 0, "already up to date");
        // As if an earlier build had other tempos and names; the player
        // then renamed segment b and chose its tempo.
        for id in [a, b] {
            st.set_item(
                id,
                &Setting::TargetBpm(60.0),
                SettingSource::Repertoire,
                "then",
            )
            .unwrap();
            st.set_item(
                id,
                &Setting::Name("Old".into()),
                SettingSource::Repertoire,
                "then",
            )
            .unwrap();
        }
        st.set_item(
            b,
            &Setting::Name("Mine".into()),
            SettingSource::Player,
            "then",
        )
        .unwrap();
        st.set_item(b, &Setting::TargetBpm(70.0), SettingSource::Player, "then")
            .unwrap();

        assert_eq!(update_all_settings(&st).unwrap(), 2);
        let a = st.segment(a).unwrap();
        assert_eq!(
            (a.name, a.target_bpm),
            (segment_name(p, &p.segments[0]), p.tempo)
        );
        let b = st.segment(b).unwrap();
        assert_eq!((b.name.as_str(), b.target_bpm), ("Mine", 70.0));
        // Its variants follow.
        let v = st
            .segments()
            .unwrap()
            .into_iter()
            .find(|r| r.parent_id == Some(b.id) && r.tempo_percent == 60)
            .unwrap();
        assert_eq!(v.target_bpm, 42.0);
        assert_eq!(update_all_settings(&st).unwrap(), 0);
    }
}

#[cfg(test)]
mod revision_tests {
    use super::*;
    use crate::view::{same_notes, segment_view};

    #[test]
    fn earlier_revisions_name_pieces_and_no_current_score() {
        let lib = library().unwrap();
        let current: Vec<String> = lib.iter().map(|p| revision_of(p).unwrap()).collect();
        let mut seen = Vec::new();
        for (id, revs) in earlier().unwrap() {
            assert!(
                lib.iter().any(|p| &p.id == id),
                "{id} is not in the library"
            );
            for r in revs {
                assert_eq!(r.len(), 64, "{id}: {r} is not a SHA-256");
                assert!(!current.contains(r), "{id}: {r} is a current score");
                assert!(!seen.contains(r), "{r} is listed twice");
                seen.push(r.clone());
            }
        }
    }

    /// Süss fel nap as it was built before notes kept the source's
    /// spelling: its B flats were written as A sharps.
    fn spelled_with_sharps() -> (Piece, String) {
        let p = pick(&["bartok-for-children-2".into()], false)
            .unwrap()
            .remove(0);
        let (_, xml) = score_of(&p).unwrap();
        let old = xml.replace(
            "<step>B</step><alter>-1</alter>",
            "<step>A</step><alter>1</alter>",
        );
        assert_ne!(old, xml);
        (p, old)
    }

    #[test]
    fn a_piece_added_before_a_rebuild_keeps_its_score_and_shows_the_new_spelling() {
        let (p, old_xml) = spelled_with_sharps();
        let old = parse_musicxml(&old_xml).unwrap();
        let (current, xml) = score_of(&p).unwrap();
        assert!(earlier().unwrap()[&p.id].contains(&old.revision));
        assert!(same_notes(&old, &current));

        // A log that added the piece before the rebuild.
        let st = Store::open_in_memory().unwrap();
        st.put_score(&old.revision, &old.title, None, &old_xml, &now())
            .unwrap();
        st.put_piece(&old.revision, &now()).unwrap();
        assert!(is_added(&st, &p).unwrap());
        assert_eq!(added_revision(&st, &p).unwrap(), Some(old.revision.clone()));
        assert_eq!(
            find(&old.revision).unwrap().map(|f| f.id),
            Some(p.id.clone())
        );

        // Adding it again defines its segments on the score already there.
        let added = add_piece(&st, &p).unwrap();
        assert!(st.find_scores(&current.revision).unwrap().is_empty());
        let rows = st.segments().unwrap();
        assert!(!rows.is_empty());
        assert!(rows.iter().all(|r| r.score_revision == old.revision));

        // It is drawn from the current score, with its notes unchanged.
        let v = segment_view(&st, added[0].id).unwrap();
        assert_eq!(v.xml, xml);
        assert_eq!(v.notes, crate::view::note_table(&old));
        assert!(v.credit.is_some());
    }

    #[test]
    fn a_score_with_other_notes_is_not_the_same() {
        let (p, _) = spelled_with_sharps();
        let (current, xml) = score_of(&p).unwrap();
        // Bar 12's C sharp played as C.
        let changed = xml.replacen(
            "<step>C</step><alter>1</alter><octave>4</octave>",
            "<step>C</step><octave>4</octave>",
            1,
        );
        assert!(!same_notes(&parse_musicxml(&changed).unwrap(), &current));
    }
}
