//! The library as the window lists it: each piece with its segments,
//! grouped by section, and how far along each is.

use crate::catalogue::{levels, tag_counts, Entry, Listed, TagCount};
use crate::repertoire;
use anyhow::Result;
use serde::Serialize;
use std::collections::HashMap;
use store::Store;
use ts_rs::TS;

#[derive(Clone, Debug, Serialize, TS)]
pub struct SegmentSummary {
    pub id: i64,
    /// `segment`, or another kind of item, as it is scheduled: a whole
    /// piece added before chains existed is a `chain` too.
    pub item_type: store::ItemType,
    /// For a hand or tempo variant, the segment it was made from.
    pub parent_id: Option<i64>,
    pub name: String,
    pub spec: String,
    pub target_bpm: f64,
    pub hands: score::Hands,
    /// Tempo as a share of the base segment's, in percent.
    pub tempo_percent: u32,
    /// The segment's place in the unfolded score: a segment's variants
    /// share it.
    pub unfolded_start: usize,
    pub unfolded_end: usize,
    pub takes: usize,
    /// Id of the latest take: ids grow, so the highest across a segment's
    /// variants is the one practised last.
    pub last_take: Option<i64>,
    /// Grade of the latest take (`ungraded` if it was not graded).
    pub last: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, TS)]
pub struct LibraryPiece {
    /// Repertoire id, or `None` for a score imported with the CLI.
    pub id: Option<String>,
    /// The piece's id in the player's library, once added.
    pub piece_id: Option<i64>,
    /// Whether Auto schedule practises it: `paused` until the player says
    /// otherwise, and for a piece not added.
    pub status: store::PieceStatus,
    pub title: String,
    pub composer: Option<String>,
    pub level: Option<u8>,
    pub licence: Option<String>,
    /// The set it comes from, for a repertoire piece that has one.
    pub collection: Option<String>,
    /// Curated and read from the score (see `practice::catalogue`).
    pub tags: Vec<String>,
    pub bars: Option<usize>,
    /// `2/4`, or `3/4, 4/4` when it changes.
    pub time: Option<String>,
    /// Target tempo in quarter notes per minute.
    pub tempo: Option<f64>,
    pub added: bool,
    /// Its segments, each with its hand and tempo variants.
    pub groups: Vec<SegmentGroup>,
    /// Takes on any of them, and the grade of the one played last.
    pub takes: usize,
    pub last: Option<String>,
    /// Its segments the player archived (not their variants): kept with
    /// their takes, no longer offered, and can be restored.
    pub archived: Vec<SegmentSummary>,
}

/// A segment and its hand and tempo variants: the same bars of the same
/// score, practised and tracked one by one.
#[derive(Clone, Debug, Serialize, TS)]
pub struct SegmentGroup {
    /// The segment itself, the one its variants were made from (else the
    /// first variant listed).
    pub id: i64,
    pub spec: String,
    /// The segment and its variants, as the log lists them.
    pub variants: Vec<SegmentSummary>,
    /// Takes on any of them, and the grade of the one played last.
    pub takes: usize,
    pub last: Option<String>,
}

/// How many takes, and the grade of the latest (take ids grow).
fn progress<'a>(segments: impl Iterator<Item = &'a SegmentSummary>) -> (usize, Option<String>) {
    let mut takes = 0;
    let mut latest: Option<&SegmentSummary> = None;
    for s in segments {
        takes += s.takes;
        if s.last_take.is_some() && latest.is_none_or(|l| s.last_take > l.last_take) {
            latest = Some(s);
        }
    }
    (takes, latest.and_then(|s| s.last.clone()))
}

/// Group segments with the segment each variant was made from, in the
/// order the first of each group is listed.
pub fn group_segments(segments: Vec<SegmentSummary>) -> Vec<SegmentGroup> {
    let mut groups: Vec<SegmentGroup> = Vec::new();
    for s in segments {
        let key = s.parent_id.unwrap_or(s.id);
        // As store::SegmentRow::is_base: not made from another.
        let is_base = s.parent_id.is_none();
        match groups.iter_mut().find(|g| {
            g.variants
                .iter()
                .any(|v| v.parent_id.unwrap_or(v.id) == key)
        }) {
            Some(g) => {
                if is_base {
                    g.id = s.id;
                    g.spec = s.spec.clone();
                }
                g.variants.push(s);
            }
            None => groups.push(SegmentGroup {
                id: s.id,
                spec: s.spec.clone(),
                variants: vec![s],
                takes: 0,
                last: None,
            }),
        }
    }
    for g in &mut groups {
        (g.takes, g.last) = progress(g.variants.iter());
    }
    groups
}

impl LibraryPiece {
    fn new(
        head: LibraryPiece,
        segments: Vec<SegmentSummary>,
        archived: Vec<SegmentSummary>,
    ) -> LibraryPiece {
        let (takes, last) = progress(segments.iter());
        LibraryPiece {
            groups: group_segments(segments),
            takes,
            last,
            archived,
            ..head
        }
    }

    pub fn segments(&self) -> impl Iterator<Item = &SegmentSummary> {
        self.groups.iter().flat_map(|g| &g.variants)
    }
}

impl Listed for LibraryPiece {
    fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    fn title(&self) -> &str {
        &self.title
    }

    fn composer(&self) -> Option<&str> {
        self.composer.as_deref()
    }

    fn collection(&self) -> Option<&str> {
        self.collection.as_deref()
    }

    fn level(&self) -> Option<u8> {
        self.level
    }

    fn tags(&self) -> &[String] {
        &self.tags
    }

    fn tempo(&self) -> Option<f64> {
        self.tempo
    }

    fn bars(&self) -> Option<usize> {
        self.bars
    }

    fn added(&self) -> bool {
        self.added
    }

    fn last_take(&self) -> Option<i64> {
        self.segments().filter_map(|s| s.last_take).max()
    }
}

#[derive(Clone, Debug, Serialize, TS)]
pub struct Library {
    /// Which library this is, of those the window was sent: an
    /// `Arrangement` says which one its indices are into.
    pub version: u64,
    pub db_path: String,
    /// The name of the profile whose pieces these are.
    pub profile: String,
    /// The repertoire in library order, then the scores imported with the
    /// CLI in the order they were added.
    pub pieces: Vec<LibraryPiece>,
    /// Every tag the pieces carry, most common first.
    pub tags: Vec<TagCount>,
    /// The levels of the pieces, lowest first.
    pub levels: Vec<u8>,
}

fn summaries(
    stats: &HashMap<i64, store::SegmentTakeStats>,
    chains: &std::collections::BTreeMap<i64, Vec<i64>>,
    rows: Vec<store::SegmentRow>,
) -> Vec<SegmentSummary> {
    rows.into_iter()
        .map(|r| {
            let st = stats.get(&r.id);
            SegmentSummary {
                id: r.id,
                item_type: if chains.contains_key(&r.id) {
                    store::ItemType::Chain
                } else {
                    r.item_type
                },
                parent_id: r.parent_id,
                name: r.name,
                spec: r.spec,
                target_bpm: r.target_bpm,
                hands: r.hands,
                tempo_percent: r.tempo_percent,
                unfolded_start: r.unfolded_start,
                unfolded_end: r.unfolded_end,
                takes: st.map_or(0, |s| s.takes),
                last_take: st.and_then(|s| s.last_take),
                last: st.and_then(|s| s.last_grade.clone()),
            }
        })
        .collect()
}

/// Every piece of the repertoire (`catalogue`), added or not, and every
/// score imported into the log, with the segments the log offers in each.
pub fn library(
    st: &Store,
    catalogue: &[Entry],
    db_path: String,
    profile: String,
) -> Result<Library> {
    // Archived segments, and the variants of an archived segment, are kept
    // in the log but no longer offered: an archived segment is listed apart,
    // to be restored.
    let (archived, all): (Vec<_>, Vec<_>) = st.segments()?.into_iter().partition(|s| s.archived);
    let archived: Vec<_> = archived.into_iter().filter(|s| s.is_base()).collect();
    let stats = st.segment_take_stats()?;
    let chains = st.chains()?;
    let score_titles = st.score_titles()?;
    let library_pieces = st.pieces()?;
    let in_library: HashMap<&str, &store::PieceRow> = library_pieces
        .iter()
        .map(|p| (p.score_revision.as_str(), p))
        .collect();
    // Each score's rows, grouped once rather than looked for per piece.
    let by_score = |rows: Vec<store::SegmentRow>| {
        let mut out: HashMap<String, Vec<store::SegmentRow>> = HashMap::new();
        for r in rows {
            out.entry(r.score_revision.clone()).or_default().push(r);
        }
        out
    };
    let (all, archived) = (by_score(all), by_score(archived));
    let rows_of = |rev: &str| all.get(rev).cloned().unwrap_or_default();
    let archived_of = |rev: &str| archived.get(rev).cloned().unwrap_or_default();
    let mut pieces = Vec::new();
    for Entry {
        piece: p,
        facts,
        revision,
        ..
    } in catalogue
    {
        // A piece added before its score was rebuilt stays under the
        // revision it was added with.
        let added = repertoire::revisions_of(p)?
            .into_iter()
            .find(|rev| in_library.contains_key(rev.as_str()));
        let rev = added.as_ref().unwrap_or(revision);
        let row = added.as_deref().map(|r| in_library[r]);
        let head = LibraryPiece {
            id: Some(p.id.clone()),
            piece_id: row.map(|r| r.id),
            status: row.map(|r| r.status).unwrap_or_default(),
            title: p.title.clone(),
            composer: Some(p.composer.clone()),
            level: Some(p.level),
            licence: Some(p.licence.clone()),
            collection: p.collection.clone(),
            tags: facts.tags.clone(),
            bars: Some(facts.bars),
            time: Some(facts.time.clone()),
            tempo: Some(p.tempo),
            added: added.is_some(),
            ..LibraryPiece::default()
        };
        pieces.push(LibraryPiece::new(
            head,
            summaries(&stats, &chains, rows_of(rev)),
            summaries(&stats, &chains, archived_of(rev)),
        ));
    }
    // Pieces imported with the CLI, in the order they were added, even with
    // no segments yet or all of them archived.
    for p in &library_pieces {
        if repertoire::find(&p.score_revision)?.is_some() {
            continue;
        }
        let rev = &p.score_revision;
        let head = LibraryPiece {
            piece_id: Some(p.id),
            status: p.status,
            title: score_titles.get(rev).cloned().unwrap_or_default(),
            added: true,
            ..LibraryPiece::default()
        };
        pieces.push(LibraryPiece::new(
            head,
            summaries(&stats, &chains, rows_of(rev)),
            summaries(&stats, &chains, archived_of(rev)),
        ));
    }
    Ok(Library {
        version: 0,
        db_path,
        profile,
        tags: tag_counts(&pieces),
        levels: levels(&pieces),
        pieces,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue::{Query, Sort};
    use score::Hands;

    fn seg(id: i64, parent: Option<i64>, hands: Hands, pct: u32) -> SegmentSummary {
        SegmentSummary {
            id,
            item_type: store::ItemType::Segment,
            parent_id: parent,
            name: format!("s{id}"),
            spec: "1-4".into(),
            target_bpm: 100.0,
            hands,
            tempo_percent: pct,
            unfolded_start: 0,
            unfolded_end: 3,
            takes: 0,
            last_take: None,
            last: None,
        }
    }

    fn played(mut s: SegmentSummary, takes: usize, last_take: i64, last: &str) -> SegmentSummary {
        s.takes = takes;
        s.last_take = Some(last_take);
        s.last = Some(last.into());
        s
    }

    #[test]
    fn variants_are_grouped_with_their_segment() {
        let mut chain = seg(2, None, Hands::Both, 100);
        chain.item_type = store::ItemType::Chain;
        let groups = group_segments(vec![
            seg(1, None, Hands::Both, 100),
            // A chain over the same bars is an item of its own.
            chain,
            seg(3, Some(1), Hands::Right, 60),
            seg(4, None, Hands::Both, 100),
            seg(5, Some(4), Hands::Left, 80),
            seg(6, Some(1), Hands::Both, 60),
        ]);
        let ids: Vec<(i64, Vec<i64>)> = groups
            .iter()
            .map(|g| (g.id, g.variants.iter().map(|v| v.id).collect()))
            .collect();
        assert_eq!(ids, [(1, vec![1, 3, 6]), (2, vec![2]), (4, vec![4, 5])]);
    }

    #[test]
    fn a_group_counts_takes_and_shows_the_grade_of_the_last() {
        let g = &group_segments(vec![
            played(seg(1, None, Hands::Both, 100), 1, 4, "hard"),
            played(seg(2, Some(1), Hands::Right, 60), 2, 7, "good"),
            played(seg(3, Some(1), Hands::Left, 60), 1, 5, "again"),
        ])[0];
        assert_eq!((g.takes, g.last.as_deref()), (4, Some("good")));
    }

    fn piece(id: Option<&str>, title: &str, f: impl FnOnce(&mut LibraryPiece)) -> LibraryPiece {
        let mut p = LibraryPiece {
            id: id.map(String::from),
            title: title.into(),
            added: id.is_none(),
            ..LibraryPiece::default()
        };
        f(&mut p);
        p
    }

    fn practised(last_take: i64) -> Vec<SegmentGroup> {
        group_segments(vec![played(
            seg(1, None, Hands::Both, 100),
            1,
            last_take,
            "good",
        )])
    }

    fn lib() -> Vec<LibraryPiece> {
        let tags = |t: &[&str]| t.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        vec![
            piece(Some("hot-cross-buns"), "Hot Cross Buns", |p| {
                p.composer = Some("Traditional (English)".into());
                p.level = Some(1);
                p.tags = tags(&["folk-song", "five-finger"]);
                p.bars = Some(8);
                p.tempo = Some(80.0);
            }),
            piece(
                Some("schumann-op68-10"),
                "The Happy Farmer, Album for the Young op. 68 no. 10",
                |p| {
                    p.composer = Some("Robert Schumann".into());
                    p.collection = Some("Album for the Young op. 68".into());
                    p.level = Some(3);
                    p.tags = tags(&["character-piece", "left-hand-melody", "chords"]);
                    p.bars = Some(21);
                    p.tempo = Some(84.0);
                    p.added = true;
                    p.groups = practised(7);
                },
            ),
            piece(
                Some("bartok-for-children-3"),
                "Elvesztettem páromat, For Children book 1 no. 3",
                |p| {
                    p.composer = Some("Béla Bartók".into());
                    p.collection = Some("For Children, book 1".into());
                    p.level = Some(2);
                    p.tags = tags(&["folk-song", "chords"]);
                    p.bars = Some(25);
                    p.tempo = Some(72.0);
                    p.added = true;
                    p.groups = practised(12);
                },
            ),
            piece(Some("ode-to-joy"), "Ode to Joy", |p| {
                p.composer = Some("Ludwig van Beethoven".into());
                p.level = Some(1);
                p.tags = tags(&["classical-theme", "five-finger"]);
                p.bars = Some(16);
                p.tempo = Some(84.0);
            }),
            piece(None, "My own score", |p| p.groups = practised(3)),
        ]
    }

    fn ids(q: Query) -> Vec<Option<String>> {
        let lib = lib();
        q.arrange(&lib)
            .into_iter()
            .map(|i| lib[i].id.clone())
            .collect()
    }

    fn some(ids: &[&str]) -> Vec<Option<String>> {
        ids.iter()
            .map(|s| (!s.is_empty()).then(|| s.to_string()))
            .collect()
    }

    fn sorted(sort: Sort) -> Query {
        Query {
            sort,
            ..Query::default()
        }
    }

    #[test]
    fn the_library_sorts_with_imported_scores_last() {
        // By level, keeping the library order within a level.
        assert_eq!(
            ids(Query::default()),
            some(&[
                "hot-cross-buns",
                "ode-to-joy",
                "bartok-for-children-3",
                "schumann-op68-10",
                ""
            ])
        );
        assert_eq!(
            ids(sorted(Sort::Title)),
            some(&[
                "bartok-for-children-3",
                "hot-cross-buns",
                "ode-to-joy",
                "schumann-op68-10",
                ""
            ])
        );
        assert_eq!(
            ids(sorted(Sort::Composer)),
            some(&[
                "bartok-for-children-3",
                "ode-to-joy",
                "schumann-op68-10",
                "hot-cross-buns",
                ""
            ])
        );
        assert_eq!(
            ids(sorted(Sort::Tempo))[0],
            some(&["bartok-for-children-3"])[0]
        );
        assert_eq!(ids(sorted(Sort::Bars))[0], some(&["hot-cross-buns"])[0]);
        // Latest take first; never practised after, by level.
        assert_eq!(
            ids(sorted(Sort::Recent)),
            some(&[
                "bartok-for-children-3",
                "schumann-op68-10",
                "",
                "hot-cross-buns",
                "ode-to-joy"
            ])
        );
    }

    #[test]
    fn the_library_filters() {
        let text = |t: &str| Query {
            text: Some(t.into()),
            ..Query::default()
        };
        assert_eq!(ids(text("BARTOK")), some(&["bartok-for-children-3"]));
        assert_eq!(ids(text("album farmer")), some(&["schumann-op68-10"]));
        assert_eq!(ids(text("left hand")), some(&["schumann-op68-10"]));
        assert_eq!(ids(text("left-hand-melody")), some(&["schumann-op68-10"]));
        assert_eq!(ids(text("own")), some(&[""]));
        // Imported scores have no level or tags.
        let levels = Query {
            levels: vec![1, 3],
            ..Query::default()
        };
        assert_eq!(
            ids(levels),
            some(&["hot-cross-buns", "ode-to-joy", "schumann-op68-10"])
        );
        let tag = Query {
            tags: vec!["folk-song".into()],
            ..Query::default()
        };
        assert_eq!(ids(tag), some(&["hot-cross-buns", "bartok-for-children-3"]));
        let added = Query {
            added: Some(true),
            ..Query::default()
        };
        assert_eq!(
            ids(added),
            some(&["bartok-for-children-3", "schumann-op68-10", ""])
        );
        let both = Query {
            tags: vec!["chords".into()],
            levels: vec![2],
            ..Query::default()
        };
        assert_eq!(ids(both), some(&["bartok-for-children-3"]));
        // A tag the library does not know finds nothing.
        let unknown = Query {
            tags: vec!["no-such-tag".into()],
            ..Query::default()
        };
        assert!(ids(unknown).is_empty());
    }

    #[test]
    fn the_library_counts_tags_and_levels() {
        let lib = lib();
        let top: Vec<(String, usize)> = tag_counts(&lib)
            .into_iter()
            .take(3)
            .map(|t| (t.tag, t.count))
            .collect();
        assert_eq!(
            top,
            [
                ("chords".into(), 2),
                ("five-finger".into(), 2),
                ("folk-song".into(), 2)
            ]
        );
        assert_eq!(levels(&lib), [1, 2, 3]);
    }

    #[test]
    fn the_library_of_a_log_groups_each_segment_with_its_variants() {
        let st = Store::open_in_memory().unwrap();
        let p = repertoire::pick(&["schumann-op68-18".into()], false).unwrap();
        repertoire::add_piece(&st, &p[0]).unwrap();
        let lib = library(
            &st,
            &crate::catalogue::catalogue().unwrap(),
            "x".into(),
            "Default".into(),
        )
        .unwrap();
        let reaper = lib
            .pieces
            .iter()
            .find(|p| p.id.as_deref() == Some("schumann-op68-18"))
            .unwrap();
        assert!(reaper.added);
        let g = reaper.groups.iter().find(|g| g.spec == "5-8").unwrap();
        // Both hands, right and left, at 100, 80 and 60%.
        assert_eq!(g.variants.len(), 9);
        let base = g.variants.iter().find(|v| v.id == g.id).unwrap();
        assert_eq!(
            (base.hands, base.tempo_percent, base.parent_id),
            (Hands::Both, 100, None)
        );
        assert!(lib.levels.contains(&3) && lib.tags.iter().any(|t| t.tag == "folk-song"));
        assert!(reaper.archived.is_empty());

        // An archived segment is listed apart, without its variants.
        crate::items::archive_segment(&st, g.id).unwrap();
        let lib = library(
            &st,
            &crate::catalogue::catalogue().unwrap(),
            "x".into(),
            "Default".into(),
        )
        .unwrap();
        let reaper = lib
            .pieces
            .iter()
            .find(|p| p.id.as_deref() == Some("schumann-op68-18"))
            .unwrap();
        assert!(!reaper.groups.iter().any(|x| x.spec == "5-8"));
        let ids: Vec<i64> = reaper.archived.iter().map(|a| a.id).collect();
        assert_eq!(ids, [g.id]);
    }
}
