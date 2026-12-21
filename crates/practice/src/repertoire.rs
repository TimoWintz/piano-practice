//! The starter repertoire: public-domain and openly licensed pieces with
//! segments already defined. The library and its MusicXML are compiled into
//! the binary; `repertoire/build.py` makes them from Mutopia sources. Each
//! score's revision and facts are worked out when the crate is built (see
//! `build.rs`), so listing the library reads no score.
//!
//! A score can be rebuilt after players have added its piece: a later build
//! may spell a note differently. Its revision then changes, and the log keeps
//! the score the player added, with the segments and takes made on it.
//! `repertoire/revisions.json` lists each piece's earlier revisions, so that
//! a piece added under one of them is still known as that piece and still
//! counts as added.
//!
//! Each piece is split into phrase segments, and its whole piece (`all`) is
//! a chain of them: scheduled once its phrases are learnt, and always
//! playable in Free play. A log from before chains existed has the whole
//! piece as a segment; it is kept, with its takes, and given its phrases as
//! prerequisites (see [`ensure_chains`]).

use crate::pipeline::now;
use crate::variants;
use anyhow::{anyhow, bail, Result};
use score::{parse_musicxml, Score, Segment};
use serde::Deserialize;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::OnceLock;

use store::{segment_revision, ItemType, NewSegment, SegmentRow, Setting, SettingSource, Store};

const LIBRARY: &str = include_str!("../../../repertoire/library.json");
const REVISIONS: &str = include_str!("../../../repertoire/revisions.json");

/// A piece's score as the build script prepared it (see `build.rs`): its
/// revision and facts, worked out when the crate was built, and its
/// MusicXML, compressed.
struct Built {
    id: &'static str,
    revision: &'static str,
    bars: usize,
    time: &'static str,
    /// Tags read from the score (see [`crate::score_facts`]).
    derived: &'static [&'static str],
    xml: &'static [u8],
}

include!(concat!(env!("OUT_DIR"), "/repertoire.rs"));

fn built(id: &str) -> Result<&'static Built> {
    BUILT
        .iter()
        .find(|b| b.id == id)
        .ok_or_else(|| anyhow!("no score built for {id}"))
}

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

/// Every piece, in library order.
pub fn library() -> Result<Vec<Piece>> {
    Ok(pieces()?.to_vec())
}

/// [`library`], read once.
fn pieces() -> Result<&'static [Piece]> {
    static PIECES: OnceLock<Vec<Piece>> = OnceLock::new();
    if let Some(p) = PIECES.get() {
        return Ok(p);
    }
    let read = serde_json::from_str::<Library>(LIBRARY)?.pieces;
    Ok(PIECES.get_or_init(|| read))
}

/// A piece's MusicXML, as built.
pub fn score_xml(piece: &Piece) -> Result<String> {
    let packed = built(&piece.id)?.xml;
    let bytes = miniz_oxide::inflate::decompress_to_vec(packed)
        .map_err(|e| anyhow!("the score of {} is damaged: {e:?}", piece.id))?;
    Ok(String::from_utf8(bytes)?)
}

/// A piece's score, read from its MusicXML, with the MusicXML.
pub fn score_of(piece: &Piece) -> Result<(Score, String)> {
    let xml = score_xml(piece)?;
    Ok((parse_musicxml(&xml)?, xml))
}

/// The revision of a piece's score, without reading the score.
pub fn revision_of(piece: &Piece) -> Result<String> {
    Ok(built(&piece.id)?.revision.to_string())
}

/// What a piece's score says about it, without reading the score.
pub(crate) fn score_facts_of(piece: &Piece) -> Result<crate::score_facts::ScoreFacts> {
    let b = built(&piece.id)?;
    Ok(crate::score_facts::ScoreFacts {
        bars: b.bars,
        time: b.time.to_string(),
        derived: b.derived.to_vec(),
    })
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
    let id = match BUILT.iter().find(|b| b.revision == revision) {
        Some(b) => b.id,
        None => match earlier()?
            .iter()
            .find(|(_, revs)| revs.iter().any(|r| r == revision))
        {
            Some((id, _)) => id.as_str(),
            None => return Ok(None),
        },
    };
    Ok(pieces()?.iter().find(|p| p.id == id).cloned())
}

/// The bars of a piece's whole-piece segment definition.
pub const WHOLE_PIECE: &str = "all";

impl SegmentDef {
    /// The whole piece rather than one of its phrases.
    pub fn is_whole_piece(&self) -> bool {
        self.bars == WHOLE_PIECE
    }

    /// What kind of item the definition makes: a chain for the whole
    /// piece, a segment for a phrase.
    pub fn item_type(&self) -> ItemType {
        if self.is_whole_piece() {
            ItemType::Chain
        } else {
            ItemType::Segment
        }
    }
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
    let lib = pieces()?;
    if ids.is_empty() && !all {
        bail!("name the pieces to add, or add all of them");
    }
    for id in ids {
        if !lib.iter().any(|p| &p.id == id) {
            bail!("no piece {id:?} in the repertoire");
        }
    }
    Ok(lib
        .iter()
        .filter(|p| all || ids.contains(&p.id))
        .cloned()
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

/// Store a piece's score and its segments, without variants: its phrases,
/// and its whole piece as a chain of them. A piece added under an earlier
/// revision keeps it: its segments are defined there, with the player's
/// takes, rather than on a second copy of the piece.
fn add_segments(st: &Store, p: &Piece) -> Result<(Score, Vec<SegmentRow>, Vec<AddedSegment>)> {
    let (current, xml) = score_of(p)?;
    let score = match added_revision(st, p)? {
        Some(rev) if rev != current.revision => parse_musicxml(&st.score_xml(&rev)?)?,
        _ => {
            st.put_score(
                &current.revision,
                &current.title,
                Some(&format!("repertoire/{}.musicxml", p.id)),
                &xml,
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
        let item_type = def.item_type();
        // A whole piece added before chains existed is a segment: it stays
        // the item its takes were played on.
        let earlier = match item_type {
            ItemType::Chain => st.segment_by_revision(&segment_revision(
                ItemType::Segment,
                &score.revision,
                seg.start,
                seg.end,
                score::Hands::Both,
                100,
            ))?,
            _ => None,
        };
        let row = match earlier {
            Some(row) => row,
            None => {
                let name = segment_name(p, def);
                st.put_segment(
                    &NewSegment {
                        item_type,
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
                )?
                .0
            }
        };
        out.push(AddedSegment {
            id: row.id,
            bars: def.bars.clone(),
            notes: seg.expected_notes(&score).len(),
            variants: Vec::new(),
        });
        bases.push(row);
    }
    link_whole_piece(st, p, &bases)?;
    Ok((score, bases, out))
}

/// Give a piece's whole piece its phrase segments as prerequisites, those
/// it does not have yet. `rows` are the piece's base segments, one for each
/// of its definitions that is defined, matched by bars. Returns how many
/// were added.
fn link_whole_piece(st: &Store, p: &Piece, rows: &[SegmentRow]) -> Result<usize> {
    let row_of = |def: &SegmentDef| rows.iter().find(|r| r.spec == def.bars);
    let Some(whole) = p
        .segments
        .iter()
        .find(|d| d.is_whole_piece())
        .and_then(row_of)
    else {
        return Ok(0);
    };
    let have = st.prerequisites(whole.id)?;
    let mut added = 0;
    for part in p
        .segments
        .iter()
        .filter(|d| !d.is_whole_piece())
        .filter_map(row_of)
    {
        if part.id != whole.id && !have.contains(&part.id) {
            st.add_prerequisite(whole.id, part.id, &now())?;
            added += 1;
        }
    }
    Ok(added)
}

/// Give the whole piece of every repertoire piece in the library its
/// phrases as prerequisites, for logs from before chains existed: their
/// whole piece is a segment with none. Only appends; cheap enough to run
/// whenever a log is opened, since no score is read. Returns how many
/// prerequisites were added.
pub fn ensure_chains(st: &Store) -> Result<usize> {
    ensure_chains_among(st, &st.segments()?)
}

/// [`ensure_chains`], with every segment in the log already read.
pub fn ensure_chains_among(st: &Store, all: &[SegmentRow]) -> Result<usize> {
    let added: std::collections::HashSet<String> =
        st.pieces()?.into_iter().map(|p| p.score_revision).collect();
    if added.is_empty() {
        return Ok(0);
    }
    let mut bases: HashMap<&str, Vec<SegmentRow>> = HashMap::new();
    for r in all {
        if r.is_base() && matches!(r.item_type, ItemType::Segment | ItemType::Chain) {
            bases
                .entry(r.score_revision.as_str())
                .or_default()
                .push(r.clone());
        }
    }
    let mut linked = 0;
    for p in pieces()? {
        let Some(rev) = revisions_of(p)?.into_iter().find(|r| added.contains(r)) else {
            continue;
        };
        let rows = bases.get(rev.as_str()).map_or(&[][..], Vec::as_slice);
        linked += link_whole_piece(st, p, rows)?;
    }
    Ok(linked)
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
        .filter(|r| {
            r.score_revision == rev
                && r.is_base()
                && matches!(r.item_type, ItemType::Segment | ItemType::Chain)
        })
        .collect();
    if rows.is_empty() {
        return Ok(0);
    }
    let score = crate::pipeline::stored_score(st, rev)?;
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
/// desktop app runs it on every start, so the log is read once, and not at
/// all when nothing it depends on changed since it last ran on this log
/// (see [`settings_mark`]).
pub fn update_all_settings(st: &Store) -> Result<usize> {
    let added: std::collections::HashSet<String> =
        st.pieces()?.into_iter().map(|p| p.score_revision).collect();
    let mark = settings_mark(&added);
    if st.meta_value(SETTINGS_MARK)?.as_deref() == Some(mark.as_str()) {
        return Ok(0);
    }
    let all = st.segments()?;
    let mut changed = 0;
    for p in pieces()? {
        if let Some(rev) = revisions_of(p)?.into_iter().find(|r| added.contains(r)) {
            changed += update_settings_on(st, p, &rev, &all)?;
        }
    }
    st.set_meta_value(SETTINGS_MARK, &mark)?;
    Ok(changed)
}

/// The meta key under which [`update_all_settings`] notes what it last
/// brought the log up to date with.
const SETTINGS_MARK: &str = "repertoire_settings";

/// What the repertoire's settings of a log depend on: the library (names,
/// tempos, segment bars), the built scores, the earlier revisions, the
/// score reader version, and which pieces the log holds. Change
/// [`SETTINGS_RULES`] when the way a setting is worked out from them
/// changes.
fn settings_mark(added: &std::collections::HashSet<String>) -> String {
    use std::hash::{Hash, Hasher};
    // Not std's DefaultHasher, whose output may change between Rust
    // releases: a changed mark would only cost one more pass, but a stable
    // one keeps that pass to when something did change.
    let mut h = Fnv64::default();
    SETTINGS_RULES.hash(&mut h);
    score::PARSER_VERSION.hash(&mut h);
    LIBRARY.hash(&mut h);
    REVISIONS.hash(&mut h);
    for b in BUILT {
        b.revision.hash(&mut h);
    }
    let mut revs: Vec<&String> = added.iter().collect();
    revs.sort();
    revs.hash(&mut h);
    format!("{SETTINGS_RULES}:{:016x}", h.finish())
}

/// The version of the rules that turn the library into settings
/// ([`segment_name`], the target tempo): see [`settings_mark`].
const SETTINGS_RULES: u32 = 1;

/// FNV-1a, 64 bits.
struct Fnv64(u64);

impl Default for Fnv64 {
    fn default() -> Fnv64 {
        Fnv64(0xcbf2_9ce4_8422_2325)
    }
}

impl std::hash::Hasher for Fnv64 {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_piece_has_a_score_and_usable_segments() {
        let lib = library().unwrap();
        assert_eq!(
            lib.len(),
            BUILT.len(),
            "library.json and the built scores disagree"
        );
        for (p, b) in lib.iter().zip(BUILT) {
            assert_eq!(p.id, b.id, "the built scores are not in library order");
            let (score, _) = score_of(p).unwrap();
            // What the build script worked out is what the score says now.
            assert_eq!(score.revision, revision_of(p).unwrap(), "{}", p.id);
            assert_eq!(
                crate::score_facts::score_facts(&score),
                score_facts_of(p).unwrap(),
                "{}",
                p.id
            );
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
mod chain_tests {
    use super::*;

    fn reapers_song() -> Piece {
        pick(&["schumann-op68-18".into()], false).unwrap().remove(0)
    }

    fn phrases(added: &[AddedSegment]) -> Vec<i64> {
        added
            .iter()
            .filter(|a| a.bars != WHOLE_PIECE)
            .map(|a| a.id)
            .collect()
    }

    #[test]
    fn the_whole_piece_is_a_chain_of_its_phrases() {
        let st = Store::open_in_memory().unwrap();
        let p = reapers_song();
        let added = add_piece(&st, &p).unwrap();
        let whole = added.iter().find(|a| a.bars == WHOLE_PIECE).unwrap();
        let row = st.segment(whole.id).unwrap();
        assert_eq!(row.item_type, ItemType::Chain);
        let def = p.segments.iter().find(|d| d.is_whole_piece()).unwrap();
        assert_eq!(row.name, segment_name(&p, def));
        assert_eq!(st.prerequisites(whole.id).unwrap(), phrases(&added));
        assert_eq!(
            st.chains().unwrap().into_iter().collect::<Vec<_>>(),
            [(whole.id, phrases(&added))]
        );
        // Its hand and tempo variants are there for Free play.
        assert_eq!(whole.variants.len(), 8);
        assert!(whole
            .variants
            .iter()
            .all(|&v| st.segment(v).unwrap().parent_id == Some(whole.id)));
        // Adding again, or opening the log, links nothing more.
        add_piece(&st, &p).unwrap();
        assert_eq!(ensure_chains(&st).unwrap(), 0);
        assert_eq!(st.prerequisites(whole.id).unwrap(), phrases(&added));
    }

    #[test]
    fn a_whole_piece_from_before_chains_keeps_its_item_and_gains_its_phrases() {
        let st = Store::open_in_memory().unwrap();
        let p = reapers_song();
        let (score, xml) = score_of(&p).unwrap();
        st.put_score(&score.revision, &score.title, None, &xml, "then")
            .unwrap();
        st.put_piece(&score.revision, "then").unwrap();
        // The piece as a log of version 6 had it: every definition a
        // segment, the whole piece included.
        let mut ids = Vec::new();
        for def in &p.segments {
            let seg = Segment::resolve(&score, &def.bars).unwrap();
            let (row, _) = st
                .put_segment(
                    &NewSegment {
                        item_type: ItemType::Segment,
                        parent_id: None,
                        score_revision: &score.revision,
                        name: &segment_name(&p, def),
                        spec: &def.bars,
                        unfolded_start: seg.start,
                        unfolded_end: seg.end,
                        target_bpm: p.tempo,
                        hands: score::Hands::Both,
                        tempo_percent: 100,
                        parser_version: score.parser_version,
                        unfolded_bars: Some(&seg.bars_key(&score)),
                    },
                    "then",
                )
                .unwrap();
            ids.push(row.id);
        }
        let whole = *ids.last().unwrap();
        let items_before = st.segments().unwrap().len();
        assert!(st.chains().unwrap().is_empty());

        assert_eq!(ensure_chains(&st).unwrap(), ids.len() - 1);
        assert_eq!(ensure_chains(&st).unwrap(), 0);
        assert_eq!(st.prerequisites(whole).unwrap(), &ids[..ids.len() - 1]);
        // The item is not changed: it is scheduled as a chain.
        assert_eq!(st.segment(whole).unwrap().item_type, ItemType::Segment);
        assert!(st.chains().unwrap().contains_key(&whole));
        assert_eq!(st.segments().unwrap().len(), items_before);

        // Adding the piece again reuses it rather than defining a chain.
        let added = add_piece(&st, &p).unwrap();
        let again = added.iter().find(|a| a.bars == WHOLE_PIECE).unwrap();
        assert_eq!(again.id, whole);
        assert_eq!(again.variants.len(), 8);
        assert!(st
            .segments()
            .unwrap()
            .iter()
            .all(|r| r.item_type == ItemType::Segment));
        assert_eq!(st.chains().unwrap().len(), 1);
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

        // Nothing it depends on changed: the next start does not look.
        st.set_item(
            a.id,
            &Setting::Name("Old".into()),
            SettingSource::Repertoire,
            "then",
        )
        .unwrap();
        assert_eq!(update_all_settings(&st).unwrap(), 0);
        // A log last brought up to date with another library is looked at.
        st.set_meta_value(SETTINGS_MARK, "0:0").unwrap();
        assert_eq!(update_all_settings(&st).unwrap(), 1);
    }

    #[test]
    fn the_settings_mark_follows_the_pieces_held() {
        let none = settings_mark(&Default::default());
        assert_eq!(none, settings_mark(&Default::default()));
        let one = settings_mark(&[revision_of(&library().unwrap()[0]).unwrap()].into());
        assert_ne!(none, one);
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
    /// spelling or beams: its B flats were written as A sharps, without `<beam>`.
    fn spelled_with_sharps() -> (Piece, String) {
        let p = pick(&["bartok-for-children-2".into()], false)
            .unwrap()
            .remove(0);
        let (_, xml) = score_of(&p).unwrap();
        let mut old = String::with_capacity(xml.len());
        let mut rest = xml.as_str();
        while let Some(i) = rest.find("<beam ") {
            old.push_str(&rest[..i]);
            let end = rest[i..].find("</beam>").unwrap() + "</beam>".len();
            rest = &rest[i + end..];
        }
        old.push_str(rest);
        let old = old.replace(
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
