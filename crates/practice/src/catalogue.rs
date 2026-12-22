//! Finding a piece in the repertoire: tags, facts read from each score, and
//! a query that filters and sorts the library.
//!
//! A piece's tags are the ones written for it in `library.json` (what it is
//! and what it teaches) and the ones read from its score (chords, staccato,
//! repeats, a pickup). Both come from [`TAGS`], so a tag means the same in
//! every piece.

use crate::repertoire::{self, library, Piece};
use crate::score_facts::{score_facts, ScoreFacts};
use anyhow::{bail, Result};
use score::Score;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A tag a piece can carry.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Tag {
    pub name: &'static str,
    pub about: &'static str,
    /// Read from the score, never written in `library.json`.
    pub derived: bool,
}

const fn curated(name: &'static str, about: &'static str) -> Tag {
    Tag {
        name,
        about,
        derived: false,
    }
}

const fn derived(name: &'static str, about: &'static str) -> Tag {
    Tag {
        name,
        about,
        derived: true,
    }
}

/// Every tag, in the order they are listed.
pub const TAGS: &[Tag] = &[
    curated("folk-song", "a traditional tune, or a setting of one"),
    curated("classical", "an original classical piece"),
    curated("classical-theme", "a famous theme from a larger work"),
    curated("song", "a composed song"),
    curated("character-piece", "a short piece with a title and a mood"),
    curated(
        "christmas",
        "a Christmas song or carol, or a piece about Christmas",
    ),
    curated("five-finger", "each hand stays in one five-finger position"),
    curated("position-shifts", "a hand moves to a new position"),
    curated(
        "left-hand-melody",
        "the left hand takes the tune for a while",
    ),
    curated(
        "canon",
        "the hands play the same tune, one behind the other",
    ),
    curated("ostinato", "the left hand repeats a short pattern"),
    curated("two-voices", "one hand holds two voices"),
    derived("chords", "a hand plays two or more keys at once"),
    derived("staccato", "some notes are detached"),
    derived("repeats", "a section is played twice"),
    derived("pickup", "the piece starts before its first full bar"),
];

/// The tag named `name`, written with spaces or hyphens in any case
/// (`folk song`, `Folk-Song`).
pub fn tag(name: &str) -> Result<&'static Tag> {
    let want = name.trim().to_lowercase().replace([' ', '_'], "-");
    match TAGS.iter().find(|t| t.name == want) {
        Some(t) => Ok(t),
        None => bail!(
            "no tag {name:?}; the tags are {}",
            TAGS.iter().map(|t| t.name).collect::<Vec<_>>().join(", ")
        ),
    }
}

/// What the score says about a piece.
#[derive(Clone, Debug, Serialize)]
pub struct Facts {
    /// Written bars, a pickup included.
    pub bars: usize,
    /// Time signatures in order of appearance: `2/4`, or `3/4, 4/4`.
    pub time: String,
    /// The piece's tags, curated then derived, in [`TAGS`] order.
    pub tags: Vec<String>,
}

/// What a piece's score says about it, read from the score.
pub fn facts(piece: &Piece, score: &Score) -> Facts {
    with_tags(piece, score_facts(score))
}

/// The piece's own tags with those read from its score, in [`TAGS`] order.
fn with_tags(piece: &Piece, f: ScoreFacts) -> Facts {
    let tags = TAGS
        .iter()
        .filter(|t| piece.tags.iter().any(|p| p == t.name) || f.derived.contains(&t.name))
        .map(|t| t.name.to_string())
        .collect();
    Facts {
        bars: f.bars,
        time: f.time,
        tags,
    }
}

/// A piece with its facts.
#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    pub piece: Piece,
    pub facts: Facts,
    /// Its place in `library.json`.
    pub order: usize,
    /// Its score's revision.
    pub revision: String,
}

/// The whole library with the facts of every piece, in library order. The
/// facts were read from the scores when the crate was built, so no score
/// is read here.
pub fn catalogue() -> Result<Vec<Entry>> {
    library()?
        .into_iter()
        .enumerate()
        .map(|(order, piece)| {
            let facts = with_tags(&piece, repertoire::score_facts_of(&piece)?);
            let revision = repertoire::revision_of(&piece)?;
            Ok(Entry {
                piece,
                facts,
                order,
                revision,
            })
        })
        .collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    /// By level, then in library order: the order to learn them in.
    #[default]
    Level,
    /// As `library.json` lists them, set by set.
    Library,
    Title,
    /// By the composer's surname, then in library order.
    Composer,
    /// Slowest target tempo first.
    Tempo,
    /// Shortest first.
    Bars,
    /// The one practised last first; never practised last, by level.
    Recent,
}

impl Sort {
    /// The orders `piano repertoire list` offers (it does not know when a
    /// piece was practised).
    pub const NAMES: &'static [&'static str] =
        &["level", "library", "title", "composer", "tempo", "bars"];

    pub fn parse(s: &str) -> Result<Sort> {
        Ok(match s.trim().to_lowercase().as_str() {
            "level" => Sort::Level,
            "library" => Sort::Library,
            "title" => Sort::Title,
            "composer" => Sort::Composer,
            "tempo" => Sort::Tempo,
            "bars" | "length" => Sort::Bars,
            _ => bail!("no sort {s:?}; sort by {}", Sort::NAMES.join(", ")),
        })
    }
}

/// A piece as a list shows it: a repertoire piece, or a score imported
/// into the log (which has no id, level or tags).
pub trait Listed {
    fn id(&self) -> Option<&str>;
    fn title(&self) -> &str;
    fn composer(&self) -> Option<&str>;
    fn collection(&self) -> Option<&str>;
    fn level(&self) -> Option<u8>;
    /// Tag names, in [`TAGS`] order.
    fn tags(&self) -> &[String];
    /// Target tempo in quarter notes per minute.
    fn tempo(&self) -> Option<f64>;
    fn bars(&self) -> Option<usize>;
    /// Whether the log has it.
    fn added(&self) -> bool;
    /// The latest take of any of its segments: take ids grow.
    fn last_take(&self) -> Option<i64>;
}

/// The repertoire alone does not know the log: an entry counts as not
/// added and never practised. Filter entries by the log yourself.
impl Listed for Entry {
    fn id(&self) -> Option<&str> {
        Some(&self.piece.id)
    }
    fn title(&self) -> &str {
        &self.piece.title
    }
    fn composer(&self) -> Option<&str> {
        Some(&self.piece.composer)
    }
    fn collection(&self) -> Option<&str> {
        self.piece.collection.as_deref()
    }
    fn level(&self) -> Option<u8> {
        Some(self.piece.level)
    }
    fn tags(&self) -> &[String] {
        &self.facts.tags
    }
    fn tempo(&self) -> Option<f64> {
        Some(self.piece.tempo)
    }
    fn bars(&self) -> Option<usize> {
        Some(self.facts.bars)
    }
    fn added(&self) -> bool {
        false
    }
    fn last_take(&self) -> Option<i64> {
        None
    }
}

/// Which pieces to show, and in what order. Every condition must hold.
#[derive(Clone, Debug, Default, Deserialize, TS)]
#[serde(default)]
pub struct Query {
    /// The levels to show; empty for every level. A score imported with
    /// the CLI has none, so a level leaves it out.
    pub levels: Vec<u8>,
    /// Tag names (see [`tag`]); a piece must carry all of them.
    pub tags: Vec<String>,
    /// Words to find in the title, composer, collection, id or tags. Case
    /// and accents do not matter: `bartok` finds Bartók.
    pub text: Option<String>,
    /// Only the pieces added to the log (`true`) or only the others.
    pub added: Option<bool>,
    pub sort: Sort,
}

/// `2` or `2-3`: the levels in that range.
pub fn parse_levels(s: &str) -> Result<Vec<u8>> {
    let (a, b) = s.split_once('-').unwrap_or((s, s));
    match (a.trim().parse::<u8>(), b.trim().parse::<u8>()) {
        (Ok(a), Ok(b)) if a <= b => Ok((a..=b).collect()),
        _ => bail!("levels are a number or a range, like 2 or 2-3, not {s:?}"),
    }
}

/// Lower case without accents, for matching typed text.
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'ě' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ő' => 'o',
            'ú' | 'ù' | 'û' | 'ü' | 'ű' | 'ů' => 'u',
            'ç' | 'č' => 'c',
            'ř' => 'r',
            'š' => 's',
            'ž' => 'z',
            'ñ' | 'ň' => 'n',
            'ý' => 'y',
            c => c,
        })
        .collect()
}

/// The composer's surname, for sorting: `Béla Bartók` → `Bartók`,
/// `Traditional (French)` → `Traditional`.
pub fn surname(composer: &str) -> &str {
    composer
        .split_whitespace()
        .rev()
        .find(|w| !w.starts_with('('))
        .unwrap_or(composer)
}

/// What a sort compares, before the list's own order breaks ties. A
/// total order: numbers by `f64::total_cmp`, so even a NaN has a place.
enum Key {
    Num(f64),
    Text(String),
}

impl Ord for Key {
    fn cmp(&self, other: &Key) -> std::cmp::Ordering {
        match (self, other) {
            (Key::Num(a), Key::Num(b)) => a.total_cmp(b),
            (Key::Text(a), Key::Text(b)) => a.cmp(b),
            (Key::Num(_), Key::Text(_)) => std::cmp::Ordering::Less,
            (Key::Text(_), Key::Num(_)) => std::cmp::Ordering::Greater,
        }
    }
}

impl PartialOrd for Key {
    fn partial_cmp(&self, other: &Key) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Key {
    fn eq(&self, other: &Key) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Key {}

impl Query {
    /// Check the tags, so that a typo is an error rather than no pieces.
    pub fn validate(&self) -> Result<()> {
        for t in &self.tags {
            tag(t)?;
        }
        Ok(())
    }

    pub fn matches(&self, p: &impl Listed) -> bool {
        if self.added.is_some_and(|want| want != p.added()) {
            return false;
        }
        if !self.levels.is_empty() && !p.level().is_some_and(|l| self.levels.contains(&l)) {
            return false;
        }
        for t in &self.tags {
            let Ok(t) = tag(t) else { return false };
            if !p.tags().iter().any(|have| have == t.name) {
                return false;
            }
        }
        if let Some(text) = &self.text {
            // Tags both as printed (`folk-song`) and as words (`folk song`).
            let tags = p.tags().join(" ");
            let hay = fold(&format!(
                "{} {} {} {} {tags} {}",
                p.id().unwrap_or(""),
                p.title(),
                p.composer().unwrap_or(""),
                p.collection().unwrap_or(""),
                tags.replace('-', " ")
            ));
            if !fold(text).split_whitespace().all(|w| hay.contains(w)) {
                return false;
            }
        }
        true
    }

    fn keys(&self, p: &impl Listed) -> Vec<Key> {
        let imported = Key::Num(if p.id().is_none() { 1.0 } else { 0.0 });
        let level = Key::Num(p.level().map_or(99.0, f64::from));
        match self.sort {
            Sort::Library => vec![imported],
            Sort::Level => vec![imported, level],
            Sort::Title => vec![imported, Key::Text(fold(p.title()))],
            Sort::Composer => vec![
                imported,
                Key::Text(fold(surname(p.composer().unwrap_or("")))),
            ],
            Sort::Tempo => vec![imported, Key::Num(p.tempo().unwrap_or(f64::INFINITY))],
            Sort::Bars => vec![
                imported,
                Key::Num(p.bars().map_or(f64::INFINITY, |b| b as f64)),
            ],
            Sort::Recent => vec![
                Key::Num(-(p.last_take().unwrap_or(0) as f64)),
                imported,
                level,
            ],
        }
    }

    /// The indices of the pieces that match, in order. The list's own
    /// order breaks ties, and imported scores come after the repertoire.
    pub fn arrange(&self, pieces: &[impl Listed]) -> Vec<usize> {
        let mut shown: Vec<(Vec<Key>, usize)> = pieces
            .iter()
            .enumerate()
            .filter(|(_, p)| self.matches(*p))
            .map(|(i, p)| (self.keys(p), i))
            .collect();
        shown.sort();
        shown.into_iter().map(|(_, i)| i).collect()
    }

    /// The entries that match, sorted.
    pub fn select(&self, entries: Vec<Entry>) -> Vec<Entry> {
        let order = self.arrange(&entries);
        let mut slots: Vec<Option<Entry>> = entries.into_iter().map(Some).collect();
        order.into_iter().filter_map(|i| slots[i].take()).collect()
    }
}

/// A tag and how many pieces carry it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, TS)]
pub struct TagCount {
    pub tag: String,
    pub count: usize,
}

/// Every tag the pieces carry, with how many carry it, most common first.
pub fn tag_counts(pieces: &[impl Listed]) -> Vec<TagCount> {
    let mut counts: Vec<TagCount> = Vec::new();
    for t in pieces.iter().flat_map(|p| p.tags()) {
        match counts.iter_mut().find(|c| &c.tag == t) {
            Some(c) => c.count += 1,
            None => counts.push(TagCount {
                tag: t.clone(),
                count: 1,
            }),
        }
    }
    counts.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.tag.cmp(&b.tag)));
    counts
}

/// The levels of the pieces, lowest first.
pub fn levels(pieces: &[impl Listed]) -> Vec<u8> {
    let mut out: Vec<u8> = pieces.iter().filter_map(|p| p.level()).collect();
    out.sort_unstable();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(q: &Query) -> Vec<String> {
        q.select(catalogue().unwrap())
            .into_iter()
            .map(|e| e.piece.id)
            .collect()
    }

    #[test]
    fn the_tags_read_from_scores_are_the_derived_tags() {
        let derived: Vec<&str> = TAGS.iter().filter(|t| t.derived).map(|t| t.name).collect();
        assert_eq!(derived, crate::score_facts::DERIVED);
    }

    #[test]
    fn library_tags_are_known_and_not_derived() {
        for e in catalogue().unwrap() {
            for t in &e.piece.tags {
                let known = TAGS.iter().find(|k| k.name == t);
                let known = known.unwrap_or_else(|| panic!("{}: unknown tag {t:?}", e.piece.id));
                assert!(
                    !known.derived,
                    "{}: {t:?} is read from the score; do not write it",
                    e.piece.id
                );
            }
            // Every piece says what it is.
            assert!(
                [
                    "folk-song",
                    "classical",
                    "classical-theme",
                    "song",
                    "character-piece"
                ]
                .iter()
                .any(|g| e.piece.tags.iter().any(|t| t == g)),
                "{}: no genre tag",
                e.piece.id
            );
        }
    }

    #[test]
    fn tags_are_read_from_the_score() {
        let by_id = |id: &str| {
            catalogue()
                .unwrap()
                .into_iter()
                .find(|e| e.piece.id == id)
                .unwrap()
                .facts
        };
        // A pickup, no chords: one note at a time in each hand.
        let susanna = by_id("oh-susanna");
        assert!(susanna.tags.contains(&"pickup".into()), "{susanna:?}");
        assert!(!susanna.tags.contains(&"chords".into()), "{susanna:?}");
        // Repeats and staccato chords.
        let v = by_id("burgmuller-arabesque");
        for t in ["classical", "chords", "staccato", "repeats"] {
            assert!(v.tags.contains(&t.into()), "{t}: {v:?}");
        }
        assert_eq!(v.time, "2/4");
        assert_eq!(v.bars, 33);
        // Curated tags come first, in TAGS order.
        assert_eq!(
            by_id("hot-cross-buns").tags[..2],
            ["folk-song", "five-finger"]
        );
    }

    #[test]
    fn query_filters_and_sorts() {
        let all = ids(&Query::default());
        assert_eq!(all.len(), library().unwrap().len());
        // Level order keeps the library order within a level.
        assert_eq!(all[0], "hot-cross-buns");
        let lib = ids(&Query {
            sort: Sort::Library,
            ..Query::default()
        });
        assert_eq!(lib.last().unwrap(), &library().unwrap().last().unwrap().id);

        let q = Query {
            levels: vec![2],
            tags: vec!["Classical".into()],
            text: Some("petzold".into()),
            sort: Sort::Tempo,
            ..Query::default()
        };
        let got = ids(&q);
        assert_eq!(got, ["minuet-in-g-minor", "minuet-in-g"]); // 96 then 104
                                                               // A tag found by the name `piano repertoire tags` prints.
        let left = ids(&Query {
            text: Some("left-hand-melody".into()),
            ..Query::default()
        });
        assert!(left.contains(&"hot-cross-buns".to_string()), "{left:?}");
        // The Christmas pieces, starting with Jingle Bells at level 1.
        let christmas = ids(&Query {
            tags: vec!["christmas".into()],
            ..Query::default()
        });
        assert!(christmas.len() >= 7, "{christmas:?}");
        assert_eq!(christmas[0], "jingle-bells");

        let shortest = ids(&Query {
            sort: Sort::Bars,
            ..Query::default()
        });
        let entries = catalogue().unwrap();
        let bars = |id: &String| {
            entries
                .iter()
                .find(|e| &e.piece.id == id)
                .unwrap()
                .facts
                .bars
        };
        assert!(shortest.windows(2).all(|w| bars(&w[0]) <= bars(&w[1])));

        let composers = ids(&Query {
            sort: Sort::Composer,
            ..Query::default()
        });
        let composer_key = |id: &String| {
            fold(surname(
                &entries
                    .iter()
                    .find(|e| &e.piece.id == id)
                    .unwrap()
                    .piece
                    .composer,
            ))
        };
        assert!(composers
            .windows(2)
            .all(|w| composer_key(&w[0]) <= composer_key(&w[1])));
    }

    #[test]
    fn names_are_forgiving_but_typos_are_errors() {
        assert_eq!(tag("Left hand melody").unwrap().name, "left-hand-melody");
        assert!(tag("left-hand-tune").is_err());
        assert_eq!(parse_levels("2-3").unwrap(), [2, 3]);
        assert_eq!(parse_levels("1").unwrap(), [1]);
        assert!(parse_levels("3-2").is_err());
        assert_eq!(Sort::parse("Composer").unwrap(), Sort::Composer);
        assert_eq!(fold("Béla Bartók, Dvořák"), "bela bartok, dvorak");
        assert_eq!(surname("Traditional (French)"), "Traditional");
    }
}
