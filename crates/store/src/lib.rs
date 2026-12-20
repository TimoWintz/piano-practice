//! Append-only SQLite event log.
//!
//! Rows are only ever inserted: triggers reject UPDATE and DELETE. A scoring
//! change appends a new evaluation that points at the take (and at the
//! evaluation it replaces). The schema is plain so it can be read from R with
//! DBI/RSQLite.
//!
//! What a take was played against is kept apart from what the player may
//! change later. An item (`items`, with its bars in `segments`) is an
//! immutable anchor: takes point at it, and its revision hashes only what
//! defines it. Its name, target tempo and whether it is archived are
//! settings (`item_settings`), appended like everything else: the latest
//! row of each field wins, and before any, the values the item was defined
//! with. A hand or tempo variant takes its name and tempo from its segment.
//! A piece's practice status (`piece_settings`) is kept the same way.

use anyhow::{anyhow, bail, Context, Result};
use midi_io::{CaptureFailure, RawTake, TimedMessage};
use rusqlite::{params, Connection, OptionalExtension};
pub use score::Hands;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::Path;

pub const SCHEMA_VERSION: i64 = 7;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- An immutable score revision: the MusicXML text exactly as imported.
CREATE TABLE IF NOT EXISTS scores (
    revision    TEXT PRIMARY KEY,
    title       TEXT NOT NULL,
    source_name TEXT,
    musicxml    TEXT NOT NULL,
    imported_at TEXT NOT NULL
);

-- A piece in the player's library: a score they added or imported. A score
-- stored on the way (to show its bars, say) is not one.
CREATE TABLE IF NOT EXISTS pieces (
    id             INTEGER PRIMARY KEY,
    score_revision TEXT NOT NULL UNIQUE REFERENCES scores(revision),
    added_at       TEXT NOT NULL
);

-- A unit of practice with a history of its own (see docs/DESIGN.md, Item
-- types). A hand or tempo variant points at its segment.
CREATE TABLE IF NOT EXISTS items (
    id         INTEGER PRIMARY KEY,
    item_type  TEXT NOT NULL,  -- segment, seam, chain, technique, skill_node, reading_drill
    parent_id  INTEGER REFERENCES items(id),
    created_at TEXT NOT NULL
);

-- Items to be practised before another: a seam's two segments, a chain's
-- parts. A repertoire piece's whole-piece item is a chain of its phrase
-- segments; in logs from before version 7 it is a segment, and its parts
-- were added here later (see `Store::chains`).
CREATE TABLE IF NOT EXISTS item_prerequisites (
    item_id     INTEGER NOT NULL REFERENCES items(id),
    requires_id INTEGER NOT NULL REFERENCES items(id),
    created_at  TEXT NOT NULL,
    PRIMARY KEY (item_id, requires_id)
);

-- The bars an item covers in a score: what a take of it is played against.
-- `id` is the item's. Its revision hashes the boundaries in the unfolded
-- score, the hands and the tempo share; `name` and `target_bpm` are what it
-- was defined with, and `item_settings` may have changed them since. The
-- boundaries and its evaluations' note IDs mean what the score reader of
-- `parser_version` made of the score; `unfolded_bars` records the bars they
-- covered then, as written measure index and pass (`4.1 5.1 4.2`).
CREATE TABLE IF NOT EXISTS segments (
    id             INTEGER PRIMARY KEY,
    revision       TEXT NOT NULL UNIQUE,
    score_revision TEXT NOT NULL REFERENCES scores(revision),
    name           TEXT NOT NULL,
    spec           TEXT NOT NULL,
    unfolded_start INTEGER NOT NULL,
    unfolded_end   INTEGER NOT NULL,
    target_bpm     REAL NOT NULL,
    created_at     TEXT NOT NULL,
    hands          TEXT NOT NULL DEFAULT 'both',  -- both, right or left
    tempo_percent  INTEGER NOT NULL DEFAULT 100,  -- share of the base tempo
    parser_version INTEGER NOT NULL DEFAULT 1,    -- score::PARSER_VERSION
    unfolded_bars  TEXT                           -- NULL before version 6
);

-- What the player, or an update of the repertoire, set about an item. The
-- latest row of each field is the current value.
CREATE TABLE IF NOT EXISTS item_settings (
    id         INTEGER PRIMARY KEY,
    item_id    INTEGER NOT NULL REFERENCES items(id),
    created_at TEXT NOT NULL,
    field      TEXT NOT NULL,   -- name, target_bpm or archived
    value      TEXT NOT NULL,   -- the name, the tempo, or 1 or 0
    source     TEXT NOT NULL    -- player or repertoire
);

CREATE INDEX IF NOT EXISTS settings_by_item ON item_settings(item_id, field);

-- What the player set about a piece in their library: whether Auto schedule
-- brings new segments of it, only reviews, or nothing. The latest row of
-- each field is the current value; a piece with none is paused.
CREATE TABLE IF NOT EXISTS piece_settings (
    id         INTEGER PRIMARY KEY,
    piece_id   INTEGER NOT NULL REFERENCES pieces(id),
    created_at TEXT NOT NULL,
    field      TEXT NOT NULL,   -- status
    value      TEXT NOT NULL,   -- active, maintaining or paused
    source     TEXT NOT NULL    -- player or repertoire
);

CREATE INDEX IF NOT EXISTS settings_by_piece ON piece_settings(piece_id, field);

CREATE TABLE IF NOT EXISTS takes (
    id                     INTEGER PRIMARY KEY,
    segment_id             INTEGER NOT NULL REFERENCES segments(id),
    score_revision         TEXT NOT NULL,
    segment_revision       TEXT NOT NULL,
    recorded_at            TEXT NOT NULL,
    practice_day           TEXT NOT NULL,
    mode                   TEXT NOT NULL,   -- 'cold' or 'practice'
    guidance               TEXT NOT NULL,   -- 'none', 'metronome' or 'wait'
    target_bpm             REAL NOT NULL,
    source                 TEXT NOT NULL,   -- 'live' or the file it came from
    device                 TEXT,
    end_us                 INTEGER NOT NULL,
    capture_failure_at_us  INTEGER,
    capture_failure_reason TEXT
);

-- Raw MIDI messages in capture order, timestamps relative to the take start.
CREATE TABLE IF NOT EXISTS take_messages (
    take_id INTEGER NOT NULL REFERENCES takes(id),
    seq     INTEGER NOT NULL,
    t_us    INTEGER NOT NULL,
    status  INTEGER,
    data1   INTEGER,
    data2   INTEGER,
    bytes   BLOB NOT NULL,
    PRIMARY KEY (take_id, seq)
);

-- `cold_review` and `indirect_credit` are as decided when the evaluation
-- was saved; `practice::history` works both out again from the whole log,
-- in the order the takes were played.
CREATE TABLE IF NOT EXISTS evaluations (
    id                INTEGER PRIMARY KEY,
    take_id           INTEGER NOT NULL REFERENCES takes(id),
    replaces          INTEGER REFERENCES evaluations(id),
    created_at        TEXT NOT NULL,
    evaluator_version TEXT NOT NULL,
    thresholds        TEXT NOT NULL,   -- JSON
    alignment         TEXT NOT NULL,   -- JSON, by occurrence
    findings          TEXT NOT NULL,   -- JSON
    metrics           TEXT NOT NULL,   -- JSON
    passages          TEXT NOT NULL,   -- JSON: passages actually reached
    rating            TEXT,            -- again/hard/good/easy, NULL if ungraded
    rating_reasons    TEXT NOT NULL,   -- JSON list
    ungraded_reason   TEXT,
    cold_review       INTEGER NOT NULL,
    indirect_credit   TEXT NOT NULL    -- JSON: [{"item_id", "share"}]
);

CREATE INDEX IF NOT EXISTS takes_by_day ON takes(score_revision, practice_day);
CREATE INDEX IF NOT EXISTS evaluations_by_take ON evaluations(take_id);

-- The player's own judgement of a take, given before seeing the report
-- (milestone 1 validation, with the CLI's former --label).
CREATE TABLE IF NOT EXISTS player_labels (
    id          INTEGER PRIMARY KEY,
    take_id     INTEGER NOT NULL UNIQUE REFERENCES takes(id),
    created_at  TEXT NOT NULL,
    rating      TEXT NOT NULL,      -- again/hard/good/easy
    events      TEXT NOT NULL,      -- JSON list of noticed slips
    held_out    INTEGER NOT NULL    -- reserved for the final check
);

-- The player's corrections of a take's report. Each row is a full snapshot;
-- the latest row of a take is the current one. During milestone 1
-- validation a report left alone was saved as agreeing; now only
-- corrections are.
CREATE TABLE IF NOT EXISTS take_reviews (
    id            INTEGER PRIMARY KEY,
    take_id       INTEGER NOT NULL REFERENCES takes(id),
    evaluation_id INTEGER NOT NULL REFERENCES evaluations(id), -- the one shown
    created_at    TEXT NOT NULL,
    rating        TEXT NOT NULL,      -- the player's grade: the shown one unless corrected
    events        TEXT NOT NULL,      -- JSON: the slips as the player sees them
    disputed      TEXT NOT NULL,      -- JSON: findings marked as not a mistake
    missed        TEXT NOT NULL,      -- JSON: slips the evaluator did not find
    held_out      INTEGER NOT NULL    -- reserved for the final check
);

CREATE INDEX IF NOT EXISTS reviews_by_take ON take_reviews(take_id);

-- Each validation run, so it is visible when held-out takes were opened
-- and with which acceptance thresholds.
CREATE TABLE IF NOT EXISTS validation_runs (
    id                INTEGER PRIMARY KEY,
    created_at        TEXT NOT NULL,
    final             INTEGER NOT NULL, -- 1 if the held-out takes were opened
    evaluator_version TEXT NOT NULL,
    thresholds        TEXT NOT NULL,    -- JSON
    acceptance        TEXT NOT NULL,    -- JSON
    results           TEXT NOT NULL,    -- JSON
    passed            INTEGER NOT NULL
);
"#;

/// Version 5 made every segment an item, linked each variant to its
/// segment, and made a piece of every score imported so far.
const ITEMS_FROM_SEGMENTS: &str = r#"
INSERT INTO items (id, item_type, parent_id, created_at)
SELECT s.id, 'segment',
       CASE WHEN s.hands = 'both' AND s.tempo_percent = 100 THEN NULL ELSE
           (SELECT MIN(b.id) FROM segments b
            WHERE b.score_revision = s.score_revision
              AND b.unfolded_start = s.unfolded_start
              AND b.unfolded_end = s.unfolded_end
              AND b.hands = 'both' AND b.tempo_percent = 100)
       END,
       s.created_at
FROM segments s
WHERE s.id NOT IN (SELECT id FROM items)
-- Segments before their variants, so that each parent is there first.
ORDER BY CASE WHEN s.hands = 'both' AND s.tempo_percent = 100 THEN 0 ELSE 1 END, s.id;
INSERT INTO pieces (score_revision, added_at)
SELECT revision, imported_at FROM scores
WHERE revision NOT IN (SELECT score_revision FROM pieces)
ORDER BY imported_at, rowid;
"#;

const APPEND_ONLY: [&str; 13] = [
    "scores",
    "pieces",
    "piece_settings",
    "items",
    "item_prerequisites",
    "segments",
    "item_settings",
    "takes",
    "take_messages",
    "evaluations",
    "player_labels",
    "take_reviews",
    "validation_runs",
];

pub struct Store {
    conn: Connection,
}

/// The kinds of item in docs/DESIGN.md. Only segments exist so far; the
/// others are named so that the log can hold them when they come.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ItemType {
    /// A phrase of a piece, or one of its hand and tempo variants.
    #[default]
    Segment,
    /// The join between two segments.
    Seam,
    /// A section or the whole piece, made of segments.
    Chain,
    Technique,
    SkillNode,
    ReadingDrill,
}

impl ItemType {
    pub const ALL: [ItemType; 6] = [
        ItemType::Segment,
        ItemType::Seam,
        ItemType::Chain,
        ItemType::Technique,
        ItemType::SkillNode,
        ItemType::ReadingDrill,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ItemType::Segment => "segment",
            ItemType::Seam => "seam",
            ItemType::Chain => "chain",
            ItemType::Technique => "technique",
            ItemType::SkillNode => "skill_node",
            ItemType::ReadingDrill => "reading_drill",
        }
    }
}

impl std::fmt::Display for ItemType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for ItemType {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        ItemType::ALL
            .into_iter()
            .find(|t| t.as_str() == s)
            .ok_or_else(|| format!("unknown item type {s:?}"))
    }
}

/// An item with bars in a score, as it stands now: its definition, and its
/// current settings.
#[derive(Clone, Debug, PartialEq)]
pub struct SegmentRow {
    pub id: i64,
    pub item_type: ItemType,
    /// The segment a hand or tempo variant was made from.
    pub parent_id: Option<i64>,
    pub revision: String,
    pub score_revision: String,
    pub spec: String,
    pub unfolded_start: usize,
    pub unfolded_end: usize,
    pub created_at: String,
    pub hands: Hands,
    /// Tempo as a percentage of the base segment's (100 for the base).
    pub tempo_percent: u32,
    /// The current name: a variant's is its segment's with the variant's
    /// hands and tempo after it.
    pub name: String,
    /// The current target tempo: a variant's is its share of its
    /// segment's.
    pub target_bpm: f64,
    /// Put away by the player (or with its segment, for a variant): kept
    /// with its takes, but no longer offered.
    pub archived: bool,
    /// The score reader version the segment is read with
    /// (`score::PARSER_VERSION` when it was defined; 1 before schema 6).
    pub parser_version: u32,
    /// The bars the segment covered when defined (`Segment::bars_key`);
    /// `None` for segments defined before schema 6.
    pub unfolded_bars: Option<String>,
}

impl SegmentRow {
    /// Not a variant: the item its variants are made from.
    pub fn is_base(&self) -> bool {
        self.parent_id.is_none()
    }
}

pub struct NewSegment<'a> {
    pub item_type: ItemType,
    /// For a hand or tempo variant: its segment.
    pub parent_id: Option<i64>,
    pub score_revision: &'a str,
    pub name: &'a str,
    pub spec: &'a str,
    pub unfolded_start: usize,
    pub unfolded_end: usize,
    pub target_bpm: f64,
    pub hands: Hands,
    pub tempo_percent: u32,
    /// The score reader version `unfolded_start` and `unfolded_end` were
    /// worked out with; a variant's is its segment's.
    pub parser_version: u32,
    /// `Segment::bars_key` of the segment.
    pub unfolded_bars: Option<&'a str>,
}

/// A piece in the player's library.
#[derive(Clone, Debug, PartialEq)]
pub struct PieceRow {
    pub id: i64,
    pub score_revision: String,
    pub added_at: String,
    /// Whether Auto schedule practises it (see [`PieceStatus`]).
    pub status: PieceStatus,
}

/// How Auto schedule treats a piece in the library. Free play offers every
/// piece whatever its status.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum PieceStatus {
    /// New segments are started, and learnt ones reviewed.
    Active,
    /// Learnt segments are reviewed; no new ones are started.
    Maintaining,
    /// Not scheduled: played in Free play only. A piece is paused until the
    /// player says otherwise, so trying pieces never floods the schedule.
    #[default]
    Paused,
}

impl PieceStatus {
    pub const ALL: [PieceStatus; 3] = [
        PieceStatus::Active,
        PieceStatus::Maintaining,
        PieceStatus::Paused,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            PieceStatus::Active => "active",
            PieceStatus::Maintaining => "maintaining",
            PieceStatus::Paused => "paused",
        }
    }
}

impl std::fmt::Display for PieceStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for PieceStatus {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        PieceStatus::ALL
            .into_iter()
            .find(|t| t.as_str() == s)
            .ok_or_else(|| format!("unknown practice status {s:?}: active, maintaining or paused"))
    }
}

/// What helped the player during a take. Any guidance keeps a take from
/// being a cold review.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Guidance {
    /// Unguided.
    #[default]
    None,
    /// A metronome clicked through the take.
    Metronome,
    /// Wait mode: the score waited for each onset's notes, untimed. Its
    /// takes are ungraded, but still play their bars.
    Wait,
}

impl Guidance {
    pub const ALL: [Guidance; 3] = [Guidance::None, Guidance::Metronome, Guidance::Wait];

    pub fn as_str(self) -> &'static str {
        match self {
            Guidance::None => "none",
            Guidance::Metronome => "metronome",
            Guidance::Wait => "wait",
        }
    }
}

impl std::fmt::Display for Guidance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for Guidance {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        Guidance::ALL
            .into_iter()
            .find(|t| t.as_str() == s)
            .ok_or_else(|| format!("unknown guidance {s:?}: none, metronome or wait"))
    }
}

/// The modes a take is recorded in: meant as a cold review, or practice.
pub const TAKE_MODES: [&str; 2] = ["cold", "practice"];

/// Who changed a setting: the player, or a later build of the repertoire.
/// A repertoire update never overrides the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingSource {
    Player,
    Repertoire,
}

impl SettingSource {
    pub fn as_str(self) -> &'static str {
        match self {
            SettingSource::Player => "player",
            SettingSource::Repertoire => "repertoire",
        }
    }
}

/// A change to what an item is called, how fast it is meant to go, or
/// whether it is offered.
#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    Name(String),
    TargetBpm(f64),
    Archived(bool),
}

impl Setting {
    pub fn field(&self) -> &'static str {
        match self {
            Setting::Name(_) => "name",
            Setting::TargetBpm(_) => "target_bpm",
            Setting::Archived(_) => "archived",
        }
    }

    fn value(&self) -> String {
        match self {
            Setting::Name(n) => n.clone(),
            Setting::TargetBpm(t) => t.to_string(),
            Setting::Archived(a) => (*a as u8).to_string(),
        }
    }
}

/// `right hand at 60%`, `both hands at 80%`, `left hand`; `None` for both
/// hands at full tempo.
pub fn variant_label(hands: Hands, tempo_percent: u32) -> Option<String> {
    let hand = match hands {
        Hands::Both => "both hands",
        Hands::Right => "right hand",
        Hands::Left => "left hand",
    };
    match (hands, tempo_percent) {
        (Hands::Both, 100) => None,
        (_, 100) => Some(hand.to_string()),
        (_, p) => Some(format!("{hand} at {p}%")),
    }
}

/// A target scaled to a tempo step, to the nearest whole quarter note per
/// minute.
pub fn scaled_bpm(base_bpm: f64, tempo_percent: u32) -> f64 {
    (base_bpm * tempo_percent as f64 / 100.0).round().max(1.0)
}

/// A `segments` row with its item and its latest settings, before a
/// variant takes its name and tempo from its segment.
struct RawSegment {
    row: SegmentRow,
    name: Option<String>,
    target_bpm: Option<String>,
    archived: Option<String>,
}

impl RawSegment {
    /// Settings over the definition, for a row that is not a variant.
    fn own(self) -> rusqlite::Result<SegmentRow> {
        let mut row = self.row;
        if let Some(n) = self.name {
            row.name = n;
        }
        if let Some(t) = self.target_bpm {
            row.target_bpm = parse_setting(&t)?;
        }
        if let Some(a) = self.archived {
            row.archived = a == "1";
        }
        Ok(row)
    }

    /// A variant's name and tempo from its segment's, already resolved;
    /// archived when it or its segment is.
    fn variant_of(self, parent: &SegmentRow) -> rusqlite::Result<SegmentRow> {
        let mut row = self.own()?;
        if let Some(what) = variant_label(row.hands, row.tempo_percent) {
            row.name = format!("{}, {what}", parent.name);
        } else {
            row.name = parent.name.clone();
        }
        row.target_bpm = scaled_bpm(parent.target_bpm, row.tempo_percent);
        row.archived |= parent.archived;
        Ok(row)
    }
}

/// A text column parsed into one of the log's enums.
fn parse_column<T: std::str::FromStr<Err = String>>(
    r: &rusqlite::Row,
    i: usize,
) -> rusqlite::Result<T> {
    r.get::<_, String>(i)?.parse().map_err(|e: String| {
        rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, e.into())
    })
}

fn parse_setting<T: std::str::FromStr>(v: &str) -> rusqlite::Result<T>
where
    T::Err: std::fmt::Display,
{
    v.parse().map_err(|e: T::Err| {
        rusqlite::Error::FromSqlConversionFailure(
            0,
            rusqlite::types::Type::Text,
            format!("setting {v:?}: {e}").into(),
        )
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct TakeRow {
    pub id: i64,
    pub segment_id: i64,
    pub score_revision: String,
    pub segment_revision: String,
    pub recorded_at: String,
    pub practice_day: String,
    pub mode: String,
    pub guidance: Guidance,
    pub target_bpm: f64,
    pub source: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SegmentTakeStats {
    pub takes: usize,
    pub last_take: Option<i64>,
    pub last_grade: Option<String>,
}

pub struct NewTake<'a> {
    pub segment: &'a SegmentRow,
    pub recorded_at: &'a str,
    pub practice_day: &'a str,
    /// `cold` or `practice` (see [`TAKE_MODES`]).
    pub mode: &'a str,
    pub guidance: Guidance,
    pub target_bpm: f64,
    pub source: &'a str,
}

/// An evaluation as stored; the JSON fields are produced by the evaluator.
#[derive(Clone, Debug, PartialEq)]
pub struct EvaluationRecord {
    pub replaces: Option<i64>,
    pub created_at: String,
    pub evaluator_version: String,
    pub thresholds: String,
    pub alignment: String,
    pub findings: String,
    pub metrics: String,
    pub passages: String,
    pub rating: Option<String>,
    pub rating_reasons: String,
    pub ungraded_reason: Option<String>,
    pub cold_review: bool,
    pub indirect_credit: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EvaluationRow {
    pub id: i64,
    pub take_id: i64,
    pub record: EvaluationRecord,
}

/// Content hash of an item's boundaries within a score revision, with its
/// hands and tempo share. Both hands at 100 % hash as they did before
/// variants existed, and segments as they did before other items, so those
/// keep their revision.
pub fn segment_revision(
    item_type: ItemType,
    score_revision: &str,
    start: usize,
    end: usize,
    hands: Hands,
    tempo_percent: u32,
) -> String {
    let mut key = format!("{score_revision}:{start}:{end}");
    if hands != Hands::Both || tempo_percent != 100 {
        key.push_str(&format!(":{hands}:{tempo_percent}"));
    }
    if item_type != ItemType::Segment {
        key.push_str(&format!(":{item_type}"));
    }
    let mut h = Sha256::new();
    h.update(key.as_bytes());
    h.finalize()
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        if let Some(dir) = path.parent() {
            if !dir.as_os_str().is_empty() {
                std::fs::create_dir_all(dir)
                    .with_context(|| format!("creating {}", dir.display()))?;
            }
        }
        let conn = Connection::open(path).with_context(|| format!("opening {}", path.display()))?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Store> {
        Self::init(Connection::open_in_memory()?)
    }

    /// A second connection to a log already opened with [`Store::open`],
    /// for reading only: no tables are made, nothing is migrated, and
    /// SQLite refuses any write through it.
    pub fn open_reader(path: &Path) -> Result<Store> {
        let conn = Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .with_context(|| format!("opening {}", path.display()))?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let version: Option<String> = conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'schema_version'",
                [],
                |r| r.get(0),
            )
            .optional()
            .with_context(|| format!("reading {}", path.display()))?;
        if version.as_deref() != Some(SCHEMA_VERSION.to_string().as_str()) {
            bail!(
                "{} is not at schema version {SCHEMA_VERSION}; open it with Store::open first",
                path.display()
            );
        }
        Ok(Store { conn })
    }

    fn init(mut conn: Connection) -> Result<Store> {
        // The CLI and the desktop app may use one log at the same time.
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        // Check the schema version before making any changes, so an older
        // binary never mutates a database created by a newer schema.
        let has_meta: bool = conn.query_row(
            "SELECT COUNT(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = 'meta'",
            [],
            |r| r.get(0),
        )?;
        let version: Option<String> = if has_meta {
            conn.query_row(
                "SELECT value FROM meta WHERE key = 'schema_version'",
                [],
                |r| r.get(0),
            )
            .optional()?
        } else {
            None
        };
        if let Some(ref v) = version {
            if !matches!(v.as_str(), "1" | "2" | "3" | "4" | "5" | "6" | "7") {
                return Err(anyhow!(
                    "database schema version {v} is not supported (expected {SCHEMA_VERSION})"
                ));
            }
        }
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
        let tx = conn.transaction()?;
        tx.execute_batch(SCHEMA)?;
        for t in APPEND_ONLY {
            tx.execute_batch(&format!(
                "CREATE TRIGGER IF NOT EXISTS {t}_no_update BEFORE UPDATE ON {t} \
                 BEGIN SELECT RAISE(ABORT, 'the event log is append-only'); END;\n\
                 CREATE TRIGGER IF NOT EXISTS {t}_no_delete BEFORE DELETE ON {t} \
                 BEGIN SELECT RAISE(ABORT, 'the event log is append-only'); END;"
            ))?;
        }
        // Version 3 added the segments' hands and tempo share.
        let has_hands: bool = tx.query_row(
            "SELECT COUNT(*) > 0 FROM pragma_table_info('segments') WHERE name = 'hands'",
            [],
            |r| r.get(0),
        )?;
        if !has_hands {
            tx.execute_batch(
                "ALTER TABLE segments ADD COLUMN hands TEXT NOT NULL DEFAULT 'both';
                 ALTER TABLE segments ADD COLUMN tempo_percent INTEGER NOT NULL DEFAULT 100;",
            )?;
        }
        // Version 6 added the score reader version and the bars covered.
        let has_parser_version: bool = tx.query_row(
            "SELECT COUNT(*) > 0 FROM pragma_table_info('segments') WHERE name = 'parser_version'",
            [],
            |r| r.get(0),
        )?;
        if !has_parser_version {
            tx.execute_batch(
                "ALTER TABLE segments ADD COLUMN parser_version INTEGER NOT NULL DEFAULT 1;
                 ALTER TABLE segments ADD COLUMN unfolded_bars TEXT;",
            )?;
        }
        let old = version
            .as_deref()
            .and_then(|v| v.parse::<i64>().ok())
            .is_some_and(|v| v < 5);
        if old {
            tx.execute_batch(ITEMS_FROM_SEGMENTS)?;
        }
        match version {
            None => {
                tx.execute(
                    "INSERT INTO meta (key, value) VALUES ('schema_version', ?1)",
                    [SCHEMA_VERSION.to_string()],
                )?;
            }
            Some(ref v) if v == &SCHEMA_VERSION.to_string() => {}
            Some(_) => {
                tx.execute(
                    "UPDATE meta SET value = ?1 WHERE key = 'schema_version'",
                    [SCHEMA_VERSION.to_string()],
                )?;
            }
        }
        tx.commit()?;
        Ok(Store { conn })
    }

    /// The profile name kept in the log at `path`, read without changing
    /// the file: no tables are made and nothing is migrated.
    pub fn read_profile_name(path: &Path) -> Result<Option<String>> {
        let conn = Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .with_context(|| format!("opening {}", path.display()))?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let has_meta: bool = conn.query_row(
            "SELECT COUNT(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = 'meta'",
            [],
            |r| r.get(0),
        )?;
        if !has_meta {
            return Ok(None);
        }
        Ok(conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'profile_name'",
                [],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// The name of the player this log belongs to, if one was given. Each
    /// profile is a log of its own (see `practice::profiles`).
    pub fn profile_name(&self) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'profile_name'",
                [],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Name the player this log belongs to. Unlike the event tables, `meta`
    /// can change.
    pub fn set_profile_name(&self, name: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES ('profile_name', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [name],
        )?;
        Ok(())
    }

    /// A value the app keeps in the log's `meta` table, outside the event
    /// log: the profile's own state, such as the items Auto schedule was
    /// told to skip today.
    pub fn meta_value(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    /// Keep a value in the `meta` table, replacing the one before. Keys the
    /// store uses itself (`schema_version`, `profile_name`) are refused.
    pub fn set_meta_value(&self, key: &str, value: &str) -> Result<()> {
        if matches!(key, "schema_version" | "profile_name") {
            bail!("meta key {key:?} belongs to the store");
        }
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    /// Store a score revision; returns false if it was already there.
    pub fn put_score(
        &self,
        revision: &str,
        title: &str,
        source_name: Option<&str>,
        xml: &str,
        now: &str,
    ) -> Result<bool> {
        let n = self.conn.execute(
            "INSERT OR IGNORE INTO scores (revision, title, source_name, musicxml, imported_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![revision, title, source_name, xml, now],
        )?;
        Ok(n == 1)
    }

    /// The stored MusicXML of a revision.
    pub fn score_xml(&self, revision: &str) -> Result<String> {
        self.conn
            .query_row(
                "SELECT musicxml FROM scores WHERE revision = ?1",
                [revision],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| anyhow!("score revision {revision} is not in the database"))
    }

    /// Revisions starting with `prefix`, with their titles.
    pub fn find_scores(&self, prefix: &str) -> Result<Vec<(String, String)>> {
        let mut st = self.conn.prepare(
            "SELECT revision, title FROM scores WHERE substr(revision, 1, length(?1)) = ?1 ORDER BY imported_at",
        )?;
        let rows = st.query_map([prefix], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// All stored score revisions mapped to their titles, in one query.
    pub fn score_titles(&self) -> Result<std::collections::HashMap<String, String>> {
        let mut st = self.conn.prepare("SELECT revision, title FROM scores")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The piece a score is in the library as, adding it if it is not.
    /// Returns whether it was added now.
    pub fn put_piece(&self, score_revision: &str, now: &str) -> Result<(PieceRow, bool)> {
        let n = self.conn.execute(
            "INSERT OR IGNORE INTO pieces (score_revision, added_at) VALUES (?1, ?2)",
            params![score_revision, now],
        )?;
        let piece = self
            .piece(score_revision)?
            .ok_or_else(|| anyhow!("score revision {score_revision} is not in the database"))?;
        Ok((piece, n == 1))
    }

    const PIECE_QUERY: &'static str = "SELECT p.id, p.score_revision, p.added_at,
                (SELECT value FROM piece_settings x WHERE x.piece_id = p.id AND x.field = 'status' ORDER BY x.id DESC LIMIT 1)
         FROM pieces p";

    fn piece_from_row(r: &rusqlite::Row) -> rusqlite::Result<PieceRow> {
        let status: Option<String> = r.get(3)?;
        Ok(PieceRow {
            id: r.get(0)?,
            score_revision: r.get(1)?,
            added_at: r.get(2)?,
            status: match status {
                Some(s) => s.parse().map_err(|e: String| {
                    rusqlite::Error::FromSqlConversionFailure(
                        3,
                        rusqlite::types::Type::Text,
                        e.into(),
                    )
                })?,
                None => PieceStatus::default(),
            },
        })
    }

    /// The library's piece for a score revision, if it was added.
    pub fn piece(&self, score_revision: &str) -> Result<Option<PieceRow>> {
        Ok(self
            .conn
            .query_row(
                &format!("{} WHERE p.score_revision = ?1", Self::PIECE_QUERY),
                [score_revision],
                Self::piece_from_row,
            )
            .optional()?)
    }

    /// The pieces in the library, in the order they were added.
    pub fn pieces(&self) -> Result<Vec<PieceRow>> {
        let mut st = self
            .conn
            .prepare(&format!("{} ORDER BY p.id", Self::PIECE_QUERY))?;
        let rows = st.query_map([], Self::piece_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Set whether Auto schedule practises a piece of the library. Setting
    /// the status it has already appends nothing; returns whether it
    /// changed.
    pub fn set_piece_status(
        &self,
        piece_id: i64,
        status: PieceStatus,
        source: SettingSource,
        now: &str,
    ) -> Result<bool> {
        let current = self
            .pieces()?
            .into_iter()
            .find(|p| p.id == piece_id)
            .ok_or_else(|| anyhow!("no piece with id {piece_id} in the library"))?
            .status;
        if current == status {
            return Ok(false);
        }
        self.conn.execute(
            "INSERT INTO piece_settings (piece_id, created_at, field, value, source) VALUES (?1, ?2, 'status', ?3, ?4)",
            params![piece_id, now, status.as_str(), source.as_str()],
        )?;
        Ok(true)
    }

    /// Define an item with bars in a score, or find it defined already: an
    /// item is identified by its revision, whatever it is called. Returns
    /// whether it was defined now. A row of an earlier score reader version
    /// is kept, with its version, as long as it covers the same bars: its
    /// takes stay where they are.
    pub fn put_segment(&self, s: &NewSegment, now: &str) -> Result<(SegmentRow, bool)> {
        let revision = segment_revision(
            s.item_type,
            s.score_revision,
            s.unfolded_start,
            s.unfolded_end,
            s.hands,
            s.tempo_percent,
        );
        if let Some(existing) = self.segment_by_revision(&revision)? {
            if let (Some(had), Some(asked)) = (&existing.unfolded_bars, s.unfolded_bars) {
                if had != asked {
                    bail!(
                        "segment {} covers bars {had} of its score, not {asked}: the score reader changed how it unfolds the score",
                        existing.id
                    );
                }
            }
            return Ok((existing, false));
        }
        if let Some(parent) = s.parent_id {
            let p = self.segment(parent)?;
            if !p.is_base() {
                bail!("segment {parent} is itself a variant");
            }
            if p.score_revision != s.score_revision {
                bail!("a variant must be in its segment's score");
            }
        }
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO items (item_type, parent_id, created_at) VALUES (?1, ?2, ?3)",
            params![s.item_type.as_str(), s.parent_id, now],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO segments (id, revision, score_revision, name, spec, unfolded_start, unfolded_end, target_bpm, created_at, hands, tempo_percent, parser_version, unfolded_bars)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![id, revision, s.score_revision, s.name, s.spec, s.unfolded_start as i64, s.unfolded_end as i64, s.target_bpm, now, s.hands.as_str(), s.tempo_percent, s.parser_version, s.unfolded_bars],
        )?;
        tx.commit()?;
        Ok((self.segment(id)?, true))
    }

    /// Change one of an item's settings. A variant's name and tempo follow
    /// its segment's and cannot be set.
    pub fn set_item(
        &self,
        item_id: i64,
        setting: &Setting,
        source: SettingSource,
        now: &str,
    ) -> Result<()> {
        let parent: Option<i64> = self
            .conn
            .query_row(
                "SELECT parent_id FROM items WHERE id = ?1",
                [item_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| anyhow!("no item with id {item_id}"))?;
        match setting {
            Setting::Name(n) if n.trim().is_empty() => bail!("a name cannot be empty"),
            Setting::TargetBpm(t) if !(t.is_finite() && *t > 0.0) => {
                bail!("tempo must be a positive number of quarter notes per minute, not {t}")
            }
            Setting::Name(_) | Setting::TargetBpm(_) if parent.is_some() => bail!(
                "item {item_id} is a variant of {}: its name and tempo follow that segment's",
                parent.unwrap_or_default()
            ),
            _ => {}
        }
        if let (Setting::Archived(false), Some(p)) = (setting, parent) {
            if self.segment(p)?.archived {
                bail!("item {item_id} is a variant of archived segment {p}: restore that segment first");
            }
        }
        self.conn.execute(
            "INSERT INTO item_settings (item_id, created_at, field, value, source) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![item_id, now, setting.field(), setting.value(), source.as_str()],
        )?;
        Ok(())
    }

    /// Who last set one of an item's fields (`name`, `target_bpm` or
    /// `archived`), if anyone has since it was defined.
    pub fn setting_source(&self, item_id: i64, field: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT source FROM item_settings WHERE item_id = ?1 AND field = ?2 ORDER BY id DESC LIMIT 1",
                params![item_id, field],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Record that `item_id` builds on `requires_id`. Refuses a cycle.
    pub fn add_prerequisite(&self, item_id: i64, requires_id: i64, now: &str) -> Result<()> {
        if item_id == requires_id {
            bail!("an item cannot require itself");
        }
        // Refuse if `requires_id` already builds on `item_id`.
        let mut todo = vec![requires_id];
        let mut seen = std::collections::HashSet::new();
        while let Some(i) = todo.pop() {
            if i == item_id {
                bail!("item {requires_id} already builds on item {item_id}");
            }
            if seen.insert(i) {
                todo.extend(self.prerequisites(i)?);
            }
        }
        self.conn.execute(
            "INSERT OR IGNORE INTO item_prerequisites (item_id, requires_id, created_at) VALUES (?1, ?2, ?3)",
            params![item_id, requires_id, now],
        )?;
        Ok(())
    }

    /// The items `item_id` builds on directly.
    pub fn prerequisites(&self, item_id: i64) -> Result<Vec<i64>> {
        let mut st = self.conn.prepare(
            "SELECT requires_id FROM item_prerequisites WHERE item_id = ?1 ORDER BY requires_id",
        )?;
        let rows = st.query_map([item_id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every item scheduled as a chain, with the items it is made of: each
    /// item of type chain, and each segment that is not a variant but has
    /// prerequisites. That is a whole piece added before chains existed:
    /// its item stays a segment, so its takes stay where they are, and its
    /// parts were added later.
    ///
    /// Like [`Store::segments`], this includes archived chains and archived
    /// parts: a chain unlocks once its parts that are not archived are
    /// learnt, so filter on [`SegmentRow::archived`] where that matters.
    pub fn chains(&self) -> Result<std::collections::BTreeMap<i64, Vec<i64>>> {
        let mut out = std::collections::BTreeMap::new();
        let mut st = self.conn.prepare(
            "SELECT id FROM items WHERE item_type = 'chain'
             UNION
             SELECT i.id FROM items i
             WHERE i.item_type = 'segment' AND i.parent_id IS NULL
               AND EXISTS (SELECT 1 FROM item_prerequisites p WHERE p.item_id = i.id)",
        )?;
        for id in st.query_map([], |r| r.get::<_, i64>(0))? {
            out.insert(id?, Vec::new());
        }
        let mut st = self.conn.prepare(
            "SELECT item_id, requires_id FROM item_prerequisites ORDER BY item_id, requires_id",
        )?;
        for pair in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
            let (item, requires) = pair?;
            if let Some(parts) = out.get_mut(&item) {
                parts.push(requires);
            }
        }
        Ok(out)
    }

    const SEGMENT_QUERY: &'static str =
        "SELECT s.id, i.item_type, i.parent_id, s.revision, s.score_revision, s.name, s.spec,
                s.unfolded_start, s.unfolded_end, s.target_bpm, s.created_at, s.hands, s.tempo_percent,
                (SELECT value FROM item_settings x WHERE x.item_id = s.id AND x.field = 'name' ORDER BY x.id DESC LIMIT 1),
                (SELECT value FROM item_settings x WHERE x.item_id = s.id AND x.field = 'target_bpm' ORDER BY x.id DESC LIMIT 1),
                (SELECT value FROM item_settings x WHERE x.item_id = s.id AND x.field = 'archived' ORDER BY x.id DESC LIMIT 1),
                s.parser_version, s.unfolded_bars
         FROM segments s JOIN items i ON i.id = s.id";

    fn raw_segment(r: &rusqlite::Row) -> rusqlite::Result<RawSegment> {
        let text = |i: usize, e: String| {
            rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, e.into())
        };
        Ok(RawSegment {
            row: SegmentRow {
                id: r.get(0)?,
                item_type: r.get::<_, String>(1)?.parse().map_err(|e| text(1, e))?,
                parent_id: r.get(2)?,
                revision: r.get(3)?,
                score_revision: r.get(4)?,
                name: r.get(5)?,
                spec: r.get(6)?,
                unfolded_start: r.get::<_, i64>(7)? as usize,
                unfolded_end: r.get::<_, i64>(8)? as usize,
                target_bpm: r.get(9)?,
                created_at: r.get(10)?,
                hands: r.get::<_, String>(11)?.parse().map_err(|e| text(11, e))?,
                tempo_percent: r.get(12)?,
                archived: false,
                parser_version: r.get(16)?,
                unfolded_bars: r.get(17)?,
            },
            name: r.get(13)?,
            target_bpm: r.get(14)?,
            archived: r.get(15)?,
        })
    }

    fn raw_where(&self, filter: &str, arg: impl rusqlite::ToSql) -> Result<Option<RawSegment>> {
        Ok(self
            .conn
            .query_row(
                &format!("{} WHERE {filter}", Self::SEGMENT_QUERY),
                [arg],
                Self::raw_segment,
            )
            .optional()?)
    }

    /// Resolve a row's settings, and a variant's from its segment's.
    fn resolve(&self, raw: RawSegment) -> Result<SegmentRow> {
        Ok(match raw.row.parent_id {
            None => raw.own()?,
            Some(p) => {
                let parent = self
                    .raw_where("s.id = ?1", p)?
                    .ok_or_else(|| anyhow!("segment {} has no segment {p}", raw.row.id))?
                    .own()?;
                raw.variant_of(&parent)?
            }
        })
    }

    /// The item with this revision (see [`segment_revision`]), if it is
    /// defined.
    pub fn segment_by_revision(&self, revision: &str) -> Result<Option<SegmentRow>> {
        match self.raw_where("s.revision = ?1", revision)? {
            Some(raw) => Ok(Some(self.resolve(raw)?)),
            None => Ok(None),
        }
    }

    pub fn segment(&self, id: i64) -> Result<SegmentRow> {
        let raw = self
            .raw_where("s.id = ?1", id)?
            .ok_or_else(|| anyhow!("no segment with id {id}"))?;
        self.resolve(raw)
    }

    /// Every segment and variant, archived ones included, in the order
    /// they were defined.
    pub fn segments(&self) -> Result<Vec<SegmentRow>> {
        let mut st = self
            .conn
            .prepare(&format!("{} ORDER BY s.id", Self::SEGMENT_QUERY))?;
        let raws = st
            .query_map([], Self::raw_segment)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut bases: HashMap<i64, SegmentRow> = HashMap::new();
        let mut variants = Vec::new();
        let mut order = Vec::with_capacity(raws.len());
        for raw in raws {
            order.push(raw.row.id);
            if raw.row.parent_id.is_some() {
                variants.push(raw);
            } else {
                let row = raw.own()?;
                bases.insert(row.id, row);
            }
        }
        let mut resolved: HashMap<i64, SegmentRow> = HashMap::new();
        for raw in variants {
            let p = raw.row.parent_id.unwrap_or_default();
            let parent = bases
                .get(&p)
                .ok_or_else(|| anyhow!("segment {} has no segment {p}", raw.row.id))?;
            let row = raw.variant_of(parent)?;
            resolved.insert(row.id, row);
        }
        resolved.extend(bases);
        Ok(order
            .into_iter()
            .filter_map(|id| resolved.remove(&id))
            .collect())
    }

    /// Store a take with its first evaluation, atomically: the log never
    /// holds a take without an evaluation.
    pub fn insert_take_with_evaluation(
        &mut self,
        t: &NewTake,
        raw: &RawTake,
        e: &EvaluationRecord,
    ) -> Result<(i64, i64)> {
        if !TAKE_MODES.contains(&t.mode) {
            bail!("unknown take mode {:?}: cold or practice", t.mode);
        }
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO takes (segment_id, score_revision, segment_revision, recorded_at, practice_day, mode, guidance,
                                target_bpm, source, device, end_us, capture_failure_at_us, capture_failure_reason)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                t.segment.id,
                t.segment.score_revision,
                t.segment.revision,
                t.recorded_at,
                t.practice_day,
                t.mode,
                t.guidance.as_str(),
                t.target_bpm,
                t.source,
                raw.device,
                raw.end_us as i64,
                raw.capture_failure.as_ref().map(|f| f.at_us as i64),
                raw.capture_failure.as_ref().map(|f| f.reason.clone()),
            ],
        )?;
        let id = tx.last_insert_rowid();
        {
            let mut st = tx.prepare(
                "INSERT INTO take_messages (take_id, seq, t_us, status, data1, data2, bytes) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for (seq, m) in raw.messages.iter().enumerate() {
                st.execute(params![
                    id,
                    seq as i64,
                    m.t_us as i64,
                    m.bytes.first().map(|&b| b as i64),
                    m.bytes.get(1).map(|&b| b as i64),
                    m.bytes.get(2).map(|&b| b as i64),
                    m.bytes,
                ])?;
            }
        }
        let eval_id = insert_evaluation_on(&tx, id, e)?;
        tx.commit()?;
        Ok((id, eval_id))
    }

    const TAKE_COLS: &'static str =
        "id, segment_id, score_revision, segment_revision, recorded_at, practice_day, mode, guidance, target_bpm, source";

    fn take_from_row(r: &rusqlite::Row) -> rusqlite::Result<TakeRow> {
        Ok(TakeRow {
            id: r.get(0)?,
            segment_id: r.get(1)?,
            score_revision: r.get(2)?,
            segment_revision: r.get(3)?,
            recorded_at: r.get(4)?,
            practice_day: r.get(5)?,
            mode: r.get(6)?,
            guidance: parse_column(r, 7)?,
            target_bpm: r.get(8)?,
            source: r.get(9)?,
        })
    }

    /// Metadata of one take, without reading its MIDI messages.
    pub fn take_row(&self, id: i64) -> Result<TakeRow> {
        self.conn
            .query_row(
                &format!("SELECT {} FROM takes WHERE id = ?1", Self::TAKE_COLS),
                [id],
                Self::take_from_row,
            )
            .optional()?
            .ok_or_else(|| anyhow!("no take with id {id}"))
    }

    pub fn take(&self, id: i64) -> Result<(TakeRow, RawTake)> {
        let row = self.take_row(id)?;
        let (device, end_us, f_at, f_reason): (Option<String>, i64, Option<i64>, Option<String>) = self.conn.query_row(
            "SELECT device, end_us, capture_failure_at_us, capture_failure_reason FROM takes WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        let mut st = self
            .conn
            .prepare("SELECT t_us, bytes FROM take_messages WHERE take_id = ?1 ORDER BY seq")?;
        let messages = st
            .query_map([id], |r| {
                Ok(TimedMessage {
                    t_us: r.get::<_, i64>(0)? as u64,
                    bytes: r.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let capture_failure = f_at.map(|at| CaptureFailure {
            at_us: at as u64,
            reason: f_reason.unwrap_or_default(),
        });
        Ok((
            row,
            RawTake {
                device,
                messages,
                end_us: end_us as u64,
                capture_failure,
            },
        ))
    }

    pub fn takes(&self, segment: Option<i64>) -> Result<Vec<TakeRow>> {
        let sql = format!(
            "SELECT {} FROM takes WHERE (?1 IS NULL OR segment_id = ?1) ORDER BY id",
            Self::TAKE_COLS
        );
        let mut st = self.conn.prepare(&sql)?;
        let rows = st.query_map([segment], Self::take_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Take count, latest take id and latest grade for every segment that has
    /// at least one take, in a single query.
    pub fn segment_take_stats(&self) -> Result<std::collections::HashMap<i64, SegmentTakeStats>> {
        let mut st = self.conn.prepare(
            "SELECT g.segment_id,
                    g.take_count,
                    g.last_take,
                    (SELECT COALESCE(e.rating, 'ungraded')
                     FROM evaluations e
                     WHERE e.take_id = g.last_take
                     ORDER BY e.id DESC
                     LIMIT 1) AS last_grade
             FROM (
                 SELECT segment_id, COUNT(*) AS take_count, MAX(id) AS last_take
                 FROM takes
                 GROUP BY segment_id
             ) g",
        )?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                SegmentTakeStats {
                    takes: r.get::<_, i64>(1)? as usize,
                    last_take: Some(r.get::<_, i64>(2)?),
                    last_grade: r.get(3)?,
                },
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Append a further evaluation of a stored take (after a scoring change).
    pub fn insert_evaluation(&self, take_id: i64, e: &EvaluationRecord) -> Result<i64> {
        insert_evaluation_on(&self.conn, take_id, e)
    }

    /// Evaluations of a take, oldest first.
    pub fn evaluations(&self, take_id: i64) -> Result<Vec<EvaluationRow>> {
        let mut st = self.conn.prepare(
            "SELECT id, take_id, replaces, created_at, evaluator_version, thresholds, alignment, findings, metrics,
                    passages, rating, rating_reasons, ungraded_reason, cold_review, indirect_credit
             FROM evaluations WHERE take_id = ?1 ORDER BY id",
        )?;
        let rows = st.query_map([take_id], |r| {
            Ok(EvaluationRow {
                id: r.get(0)?,
                take_id: r.get(1)?,
                record: EvaluationRecord {
                    replaces: r.get(2)?,
                    created_at: r.get(3)?,
                    evaluator_version: r.get(4)?,
                    thresholds: r.get(5)?,
                    alignment: r.get(6)?,
                    findings: r.get(7)?,
                    metrics: r.get(8)?,
                    passages: r.get(9)?,
                    rating: r.get(10)?,
                    rating_reasons: r.get(11)?,
                    ungraded_reason: r.get(12)?,
                    cold_review: r.get(13)?,
                    indirect_credit: r.get(14)?,
                },
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What each take was played against and what it reached, by its
    /// latest evaluation: everything needed to tell which takes were cold
    /// reviews. Only the takes of one score on one practice day with
    /// `day`; in the order they were saved, which need not be the order they
    /// were played.
    pub fn take_exposures(&self, day: Option<(&str, &str)>) -> Result<Vec<TakeExposure>> {
        let (rev, d) = day.unzip();
        let mut st = self.conn.prepare(
            "SELECT t.id, t.segment_id, t.score_revision, t.practice_day, t.recorded_at, t.mode, t.guidance,
                    s.hands, e.passages, e.rating,
                    COALESCE(json_extract(e.metrics, '$.reached_end'), 0)
             FROM takes t
             JOIN segments s ON s.id = t.segment_id
             JOIN evaluations e ON e.id = (SELECT MAX(id) FROM evaluations WHERE take_id = t.id)
             WHERE (?1 IS NULL OR t.score_revision = ?1) AND (?2 IS NULL OR t.practice_day = ?2)
             ORDER BY t.id",
        )?;
        let rows = st.query_map(params![rev, d], |r| {
            Ok(TakeExposure {
                take_id: r.get(0)?,
                segment_id: r.get(1)?,
                score_revision: r.get(2)?,
                practice_day: r.get(3)?,
                recorded_at: r.get(4)?,
                mode: r.get(5)?,
                guidance: parse_column(r, 6)?,
                hands: r.get::<_, String>(7)?.parse().map_err(|e: String| {
                    rusqlite::Error::FromSqlConversionFailure(
                        7,
                        rusqlite::types::Type::Text,
                        e.into(),
                    )
                })?,
                passages: r.get(8)?,
                rating: r.get(9)?,
                reached_end: r.get(10)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Per take, what its latest evaluation found and how long it lasted:
    /// what the learner needs, besides the cold-review decisions, to move a
    /// segment's acquisition ladder and count practice time. A take without
    /// an evaluation still has its duration, with no findings. In the order
    /// the takes were saved.
    pub fn take_outcomes(&self) -> Result<Vec<TakeOutcome>> {
        let mut st = self.conn.prepare(
            "SELECT t.id, COALESCE(e.findings, '[]'), t.end_us,
                    COALESCE(json_extract(e.metrics, '$.notes_expected'), 0),
                    COALESCE(json_extract(e.metrics, '$.notes_correct'), 0)
             FROM takes t
             LEFT JOIN evaluations e ON e.id = (SELECT MAX(id) FROM evaluations WHERE take_id = t.id)
             ORDER BY t.id",
        )?;
        let rows = st.query_map([], |r| {
            Ok(TakeOutcome {
                take_id: r.get(0)?,
                findings: r.get(1)?,
                duration_ms: r.get::<_, i64>(2)? as f64 / 1000.0,
                notes_expected: r.get(3)?,
                notes_correct: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

/// What a take's latest evaluation found, and how long the take lasted
/// (see [`Store::take_outcomes`]).
#[derive(Clone, Debug, PartialEq)]
pub struct TakeOutcome {
    pub take_id: i64,
    /// JSON: the latest evaluation's findings (`eval::Finding`s).
    pub findings: String,
    /// From the start of the take to its end.
    pub duration_ms: f64,
    pub notes_expected: u32,
    pub notes_correct: u32,
}

/// A take as the cold-review rules see it.
#[derive(Clone, Debug, PartialEq)]
pub struct TakeExposure {
    pub take_id: i64,
    pub segment_id: i64,
    pub score_revision: String,
    pub practice_day: String,
    pub recorded_at: String,
    pub mode: String,
    pub guidance: Guidance,
    /// The hands its segment asks for.
    pub hands: Hands,
    /// JSON: the passages its latest evaluation reached.
    pub passages: String,
    /// Its latest evaluation's grade, `None` if ungraded.
    pub rating: Option<String>,
    /// Whether its latest evaluation found it played to the end of its
    /// item (`eval::Metrics::reached_end`): how an ungraded wait-mode take
    /// shows it was completed.
    pub reached_end: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LabelRow {
    pub take_id: i64,
    pub created_at: String,
    pub rating: String,
    pub events: String,
    pub held_out: bool,
}

/// A snapshot of the player's review of a take. The JSON fields hold lists
/// of annotated events.
#[derive(Clone, Debug, PartialEq)]
pub struct ReviewRow {
    pub take_id: i64,
    pub evaluation_id: i64,
    pub created_at: String,
    pub rating: String,
    pub events: String,
    pub disputed: String,
    pub missed: String,
    pub held_out: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ValidationRun {
    pub id: i64,
    pub created_at: String,
    pub final_check: bool,
    pub evaluator_version: String,
    pub thresholds: String,
    pub acceptance: String,
    pub results: String,
    pub passed: bool,
}

impl Store {
    /// Record the player's label for a take. Every fourth label is held out
    /// for the final check. Returns whether this one was.
    pub fn insert_label(
        &self,
        take_id: i64,
        rating: &str,
        events: &str,
        now: &str,
    ) -> Result<bool> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM player_labels", [], |r| r.get(0))?;
        let held_out = count % 4 == 3;
        self.conn.execute(
            "INSERT INTO player_labels (take_id, created_at, rating, events, held_out) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![take_id, now, rating, events, held_out],
        )?;
        Ok(held_out)
    }

    pub fn label(&self, take_id: i64) -> Result<Option<LabelRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT take_id, created_at, rating, events, held_out FROM player_labels WHERE take_id = ?1",
                [take_id],
                Self::label_from_row,
            )
            .optional()?)
    }

    fn label_from_row(r: &rusqlite::Row) -> rusqlite::Result<LabelRow> {
        Ok(LabelRow {
            take_id: r.get(0)?,
            created_at: r.get(1)?,
            rating: r.get(2)?,
            events: r.get(3)?,
            held_out: r.get(4)?,
        })
    }

    /// All labels, oldest first.
    pub fn labels(&self) -> Result<Vec<LabelRow>> {
        let mut st = self.conn.prepare(
            "SELECT take_id, created_at, rating, events, held_out FROM player_labels ORDER BY id",
        )?;
        let rows = st.query_map([], Self::label_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Append a snapshot of the player's review of a take. The first review
    /// of every fourth reviewed take holds it out for the final check; later
    /// snapshots keep that, and a take labelled blind keeps its label's
    /// decision, so reviewing it never moves it between the held-out and
    /// tuning sets. `review.held_out` is ignored. Returns whether the take is
    /// held out.
    pub fn insert_review(&self, review: &ReviewRow) -> Result<bool> {
        let decided = match self.review(review.take_id)? {
            Some(previous) => Some(previous.held_out),
            None => self.label(review.take_id)?.map(|l| l.held_out),
        };
        let held_out = match decided {
            Some(h) => h,
            None => {
                let count: i64 = self.conn.query_row(
                    "SELECT COUNT(DISTINCT take_id) FROM take_reviews",
                    [],
                    |r| r.get(0),
                )?;
                count % 4 == 3
            }
        };
        self.conn.execute(
            "INSERT INTO take_reviews (take_id, evaluation_id, created_at, rating, events, disputed, missed, held_out)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                review.take_id,
                review.evaluation_id,
                review.created_at,
                review.rating,
                review.events,
                review.disputed,
                review.missed,
                held_out
            ],
        )?;
        Ok(held_out)
    }

    fn review_from_row(r: &rusqlite::Row) -> rusqlite::Result<ReviewRow> {
        Ok(ReviewRow {
            take_id: r.get(0)?,
            evaluation_id: r.get(1)?,
            created_at: r.get(2)?,
            rating: r.get(3)?,
            events: r.get(4)?,
            disputed: r.get(5)?,
            missed: r.get(6)?,
            held_out: r.get(7)?,
        })
    }

    /// The latest review of a take.
    pub fn review(&self, take_id: i64) -> Result<Option<ReviewRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT take_id, evaluation_id, created_at, rating, events, disputed, missed, held_out
                 FROM take_reviews WHERE take_id = ?1 ORDER BY id DESC LIMIT 1",
                [take_id],
                Self::review_from_row,
            )
            .optional()?)
    }

    /// The latest review of every reviewed take, in the order the takes
    /// were first reviewed.
    pub fn reviews(&self) -> Result<Vec<ReviewRow>> {
        let mut st = self.conn.prepare(
            "SELECT r.take_id, r.evaluation_id, r.created_at, r.rating, r.events, r.disputed, r.missed, r.held_out
             FROM take_reviews r
             JOIN (SELECT take_id, MIN(id) AS first, MAX(id) AS last FROM take_reviews GROUP BY take_id) g
               ON r.id = g.last
             ORDER BY g.first",
        )?;
        let rows = st.query_map([], Self::review_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Each take's grade as the player corrected it: the latest review of
    /// the take, where its grade differs from that of the evaluation it
    /// reviewed. A correction undone (back to the shown grade) is none.
    /// Validation reads reviews and labels as they are; this is for
    /// scheduling, where the player's grade wins (docs/DESIGN.md).
    pub fn grade_corrections(&self) -> Result<std::collections::HashMap<i64, String>> {
        let mut st = self.conn.prepare(
            "SELECT r.take_id, r.rating
             FROM take_reviews r
             JOIN (SELECT take_id, MAX(id) AS last FROM take_reviews GROUP BY take_id) g
               ON r.id = g.last
             JOIN evaluations e ON e.id = r.evaluation_id
             WHERE e.rating IS NOT NULL AND lower(e.rating) <> lower(r.rating)",
        )?;
        let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn insert_validation_run(&self, run: &ValidationRun) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO validation_runs (created_at, final, evaluator_version, thresholds, acceptance, results, passed)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                run.created_at,
                run.final_check,
                run.evaluator_version,
                run.thresholds,
                run.acceptance,
                run.results,
                run.passed
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Final checks run so far, oldest first.
    pub fn final_checks(&self) -> Result<Vec<ValidationRun>> {
        let mut st = self.conn.prepare(
            "SELECT id, created_at, final, evaluator_version, thresholds, acceptance, results, passed
             FROM validation_runs WHERE final = 1 ORDER BY id",
        )?;
        let rows = st.query_map([], |r| {
            Ok(ValidationRun {
                id: r.get(0)?,
                created_at: r.get(1)?,
                final_check: r.get(2)?,
                evaluator_version: r.get(3)?,
                thresholds: r.get(4)?,
                acceptance: r.get(5)?,
                results: r.get(6)?,
                passed: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

fn insert_evaluation_on(conn: &Connection, take_id: i64, e: &EvaluationRecord) -> Result<i64> {
    conn.execute(
        "INSERT INTO evaluations (take_id, replaces, created_at, evaluator_version, thresholds, alignment, findings,
                                  metrics, passages, rating, rating_reasons, ungraded_reason, cold_review, indirect_credit)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            take_id,
            e.replaces,
            e.created_at,
            e.evaluator_version,
            e.thresholds,
            e.alignment,
            e.findings,
            e.metrics,
            e.passages,
            e.rating,
            e.rating_reasons,
            e.ungraded_reason,
            e.cold_review,
            e.indirect_credit
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_take() -> RawTake {
        RawTake {
            device: Some("Test piano".into()),
            messages: vec![
                TimedMessage {
                    t_us: 0,
                    bytes: vec![0x90, 60, 70],
                },
                TimedMessage {
                    t_us: 500_000,
                    bytes: vec![0x80, 60, 0],
                },
                TimedMessage {
                    t_us: 600_000,
                    bytes: vec![0xB0, 64, 127],
                },
            ],
            end_us: 1_000_000,
            capture_failure: Some(CaptureFailure {
                at_us: 900_000,
                reason: "unplugged".into(),
            }),
        }
    }

    pub(super) fn eval_record() -> EvaluationRecord {
        EvaluationRecord {
            replaces: None,
            created_at: "2026-11-29T10:00:00".into(),
            evaluator_version: "0.1.0".into(),
            thresholds: "{}".into(),
            alignment: "{}".into(),
            findings: "[]".into(),
            metrics: "{}".into(),
            passages: "[]".into(),
            rating: None,
            rating_reasons: "[]".into(),
            ungraded_reason: Some("capture failure".into()),
            cold_review: false,
            indirect_credit: "[]".into(),
        }
    }

    #[test]
    fn round_trip_and_append_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("log.sqlite3");
        let take_id;
        {
            let mut s = Store::open(&path).unwrap();
            assert!(s
                .put_score("abc", "T", Some("t.musicxml"), "<x/>", "now")
                .unwrap());
            assert!(!s
                .put_score("abc", "T", Some("t.musicxml"), "<x/>", "now")
                .unwrap());
            let (seg, new) = s
                .put_segment(
                    &NewSegment {
                        item_type: ItemType::Segment,
                        parent_id: None,
                        score_revision: "abc",
                        name: "A",
                        spec: "1-2",
                        unfolded_start: 0,
                        unfolded_end: 1,
                        target_bpm: 90.0,
                        hands: Hands::Both,
                        tempo_percent: 100,
                        parser_version: score::PARSER_VERSION,
                        unfolded_bars: None,
                    },
                    "now",
                )
                .unwrap();
            assert!(new);
            let (again, new) = s
                .put_segment(
                    &NewSegment {
                        item_type: ItemType::Segment,
                        parent_id: None,
                        score_revision: "abc",
                        name: "B",
                        spec: "1-2",
                        unfolded_start: 0,
                        unfolded_end: 1,
                        target_bpm: 80.0,
                        hands: Hands::Both,
                        tempo_percent: 100,
                        parser_version: score::PARSER_VERSION,
                        unfolded_bars: None,
                    },
                    "now",
                )
                .unwrap();
            assert!(!new);
            assert_eq!(again, seg);
            (take_id, _) = s
                .insert_take_with_evaluation(
                    &NewTake {
                        segment: &seg,
                        recorded_at: "now",
                        practice_day: "2026-11-29",
                        mode: "cold",
                        guidance: Guidance::None,
                        target_bpm: 90.0,
                        source: "live",
                    },
                    &sample_take(),
                    &eval_record(),
                )
                .unwrap();
        }
        let s = Store::open(&path).unwrap();
        let (row, raw) = s.take(take_id).unwrap();
        assert_eq!(raw, sample_take());
        assert_eq!(row.mode, "cold");
        assert_eq!(s.evaluations(take_id).unwrap()[0].record, eval_record());
        let exposed = s.take_exposures(Some(("abc", "2026-11-29"))).unwrap();
        assert_eq!(exposed.len(), 1);
        assert_eq!(
            (
                exposed[0].take_id,
                exposed[0].hands,
                exposed[0].rating.clone()
            ),
            (take_id, Hands::Both, None)
        );
        assert!(s
            .take_exposures(Some(("abc", "2026-11-30")))
            .unwrap()
            .is_empty());
        assert_eq!(s.score_xml("abc").unwrap(), "<x/>");

        assert!(!s.insert_label(take_id, "hard", "[]", "now").unwrap());
        assert!(
            s.insert_label(take_id, "good", "[]", "now").is_err(),
            "one label per take"
        );
        assert_eq!(s.label(take_id).unwrap().unwrap().rating, "hard");
        assert_eq!(s.labels().unwrap().len(), 1);

        let err = s
            .conn
            .execute("UPDATE takes SET mode = 'practice'", [])
            .unwrap_err();
        assert!(err.to_string().contains("append-only"));
        let err = s.conn.execute("DELETE FROM evaluations", []).unwrap_err();
        assert!(err.to_string().contains("append-only"));
    }
}

#[cfg(test)]
mod migration {
    use super::*;

    #[test]
    fn app_state_is_kept_in_meta() {
        let s = Store::open_in_memory().unwrap();
        assert_eq!(s.meta_value("skips").unwrap(), None);
        s.set_meta_value("skips", "a").unwrap();
        s.set_meta_value("skips", "b").unwrap();
        assert_eq!(s.meta_value("skips").unwrap().as_deref(), Some("b"));
        assert!(s.set_meta_value("schema_version", "1").is_err());
        assert!(s.set_meta_value("profile_name", "x").is_err());
    }

    #[test]
    fn profile_name_can_be_set_and_changed() {
        let s = Store::open_in_memory().unwrap();
        assert_eq!(s.profile_name().unwrap(), None);
        s.set_profile_name("Anna").unwrap();
        s.set_profile_name("Anna B.").unwrap();
        assert_eq!(s.profile_name().unwrap().as_deref(), Some("Anna B."));
    }

    #[test]
    fn profile_name_is_read_without_changing_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.sqlite3");
        Connection::open(&path).unwrap();
        assert_eq!(Store::read_profile_name(&path).unwrap(), None);
        let tables: i64 = Connection::open(&path)
            .unwrap()
            .query_row("SELECT COUNT(*) FROM sqlite_master", [], |r| r.get(0))
            .unwrap();
        assert_eq!(tables, 0);
        Store::open(&path)
            .unwrap()
            .set_profile_name("Anna")
            .unwrap();
        assert_eq!(
            Store::read_profile_name(&path).unwrap().as_deref(),
            Some("Anna")
        );
        std::fs::write(dir.path().join("bad.sqlite3"), "not a database").unwrap();
        assert!(Store::read_profile_name(&dir.path().join("bad.sqlite3")).is_err());
    }

    #[test]
    fn version_1_database_upgrades() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v1.sqlite3");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL); INSERT INTO meta VALUES ('schema_version', '1');").unwrap();
        }
        let s = Store::open(&path).unwrap();
        assert!(s.labels().unwrap().is_empty());
        assert!(s.reviews().unwrap().is_empty());
        let v: String = s
            .conn
            .query_row(
                "SELECT value FROM meta WHERE key='schema_version'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(v, SCHEMA_VERSION.to_string());
    }

    #[test]
    fn version_2_segments_read_as_both_hands_at_full_tempo() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v2.sqlite3");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 INSERT INTO meta VALUES ('schema_version', '2');
                 CREATE TABLE scores (revision TEXT PRIMARY KEY, title TEXT NOT NULL, source_name TEXT,
                     musicxml TEXT NOT NULL, imported_at TEXT NOT NULL);
                 CREATE TABLE segments (id INTEGER PRIMARY KEY, revision TEXT NOT NULL UNIQUE,
                     score_revision TEXT NOT NULL REFERENCES scores(revision), name TEXT NOT NULL,
                     spec TEXT NOT NULL, unfolded_start INTEGER NOT NULL, unfolded_end INTEGER NOT NULL,
                     target_bpm REAL NOT NULL, created_at TEXT NOT NULL);
                 INSERT INTO scores VALUES ('abc', 'T', NULL, '<x/>', 'then');",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO segments VALUES (1, ?1, 'abc', 'A', '1-2', 0, 1, 90.0, 'then')",
                [segment_revision(
                    ItemType::Segment,
                    "abc",
                    0,
                    1,
                    Hands::Both,
                    100,
                )],
            )
            .unwrap();
        }
        let s = Store::open(&path).unwrap();
        let old = s.segment(1).unwrap();
        assert_eq!((old.hands, old.tempo_percent), (Hands::Both, 100));
        assert!(old.is_base());
        assert_eq!(old.item_type, ItemType::Segment);
        // Defined before the score reader was versioned: read as version 1.
        assert_eq!(
            (old.parser_version, old.unfolded_bars.as_deref()),
            (1, None)
        );
        // Every score imported so far is a piece.
        assert_eq!(s.pieces().unwrap().len(), 1);
        let new = |hands, tempo_percent, parent_id| NewSegment {
            item_type: ItemType::Segment,
            parent_id,
            score_revision: "abc",
            name: "A",
            spec: "1-2",
            unfolded_start: 0,
            unfolded_end: 1,
            target_bpm: 54.0,
            hands,
            tempo_percent,
            parser_version: score::PARSER_VERSION,
            unfolded_bars: None,
        };
        // The same bars, both hands at full tempo: the old row.
        let (same, made) = s.put_segment(&new(Hands::Both, 100, None), "now").unwrap();
        assert!(!made);
        assert_eq!(same.id, 1);
        // Variants are new rows with their own revisions, and their name and
        // tempo from their segment.
        let (rh, made) = s
            .put_segment(&new(Hands::Right, 60, Some(1)), "now")
            .unwrap();
        assert!(made);
        assert_eq!(
            (rh.hands, rh.tempo_percent, rh.target_bpm, rh.parent_id),
            (Hands::Right, 60, 54.0, Some(1))
        );
        assert_eq!(rh.name, "A, right hand at 60%");
        let (slow, made) = s
            .put_segment(&new(Hands::Both, 60, Some(1)), "now")
            .unwrap();
        assert!(made);
        assert_ne!(rh.revision, slow.revision);
        assert_ne!(slow.revision, old.revision);
        assert_eq!(s.segments().unwrap().len(), 3);
        // A variant of a variant is refused.
        assert!(s
            .put_segment(&new(Hands::Left, 60, Some(rh.id)), "now")
            .is_err());
    }

    #[test]
    fn version_4_variants_are_linked_to_their_segment() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v4.sqlite3");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 INSERT INTO meta VALUES ('schema_version', '4');
                 CREATE TABLE scores (revision TEXT PRIMARY KEY, title TEXT NOT NULL, source_name TEXT,
                     musicxml TEXT NOT NULL, imported_at TEXT NOT NULL);
                 CREATE TABLE segments (id INTEGER PRIMARY KEY, revision TEXT NOT NULL UNIQUE,
                     score_revision TEXT NOT NULL REFERENCES scores(revision), name TEXT NOT NULL,
                     spec TEXT NOT NULL, unfolded_start INTEGER NOT NULL, unfolded_end INTEGER NOT NULL,
                     target_bpm REAL NOT NULL, created_at TEXT NOT NULL,
                     hands TEXT NOT NULL DEFAULT 'both', tempo_percent INTEGER NOT NULL DEFAULT 100);
                 INSERT INTO scores VALUES ('abc', 'T', NULL, '<x/>', '2026-01-01'), ('def', 'U', NULL, '<y/>', '2026-02-01');",
            )
            .unwrap();
            for (id, start, hands, pct, bpm, name) in [
                (1, 0, Hands::Both, 100, 90.0, "A"),
                (2, 2, Hands::Both, 100, 90.0, "B"),
                (3, 0, Hands::Right, 60, 54.0, "A, right hand at 60%"),
                (4, 2, Hands::Left, 100, 90.0, "B, left hand"),
                // A variant numbered before its segment.
                (5, 4, Hands::Right, 80, 72.0, "C, right hand at 80%"),
                (6, 4, Hands::Both, 100, 90.0, "C"),
            ] {
                conn.execute(
                    "INSERT INTO segments VALUES (?1, ?2, 'abc', ?3, 'x', ?4, ?4 + 1, ?5, 'then', ?6, ?7)",
                    params![
                        id,
                        segment_revision(ItemType::Segment, "abc", start, start + 1, hands, pct),
                        name,
                        start as i64,
                        bpm,
                        hands.as_str(),
                        pct
                    ],
                )
                .unwrap();
            }
        }
        let s = Store::open(&path).unwrap();
        let rows = s.segments().unwrap();
        assert_eq!(
            rows.iter().map(|r| r.parent_id).collect::<Vec<_>>(),
            [None, None, Some(1), Some(2), Some(6), None]
        );
        assert_eq!(
            rows.iter()
                .map(|r| (r.name.as_str(), r.target_bpm))
                .collect::<Vec<_>>(),
            [
                ("A", 90.0),
                ("B", 90.0),
                ("A, right hand at 60%", 54.0),
                ("B, left hand", 90.0),
                ("C, right hand at 80%", 72.0),
                ("C", 90.0)
            ]
        );
        assert_eq!(
            s.pieces()
                .unwrap()
                .iter()
                .map(|p| p.score_revision.as_str())
                .collect::<Vec<_>>(),
            ["abc", "def"]
        );
        // Opening it again changes nothing.
        drop(s);
        let s = Store::open(&path).unwrap();
        assert_eq!(s.segments().unwrap(), rows);
        assert_eq!(s.pieces().unwrap().len(), 2);
    }

    fn store_with_takes(n: usize) -> (Store, Vec<i64>) {
        let mut s = Store::open_in_memory().unwrap();
        s.put_score("abc", "T", None, "<x/>", "now").unwrap();
        let (seg, _) = s
            .put_segment(
                &NewSegment {
                    item_type: ItemType::Segment,
                    parent_id: None,
                    score_revision: "abc",
                    name: "A",
                    spec: "1",
                    unfolded_start: 0,
                    unfolded_end: 0,
                    target_bpm: 90.0,
                    hands: Hands::Both,
                    tempo_percent: 100,
                    parser_version: score::PARSER_VERSION,
                    unfolded_bars: None,
                },
                "now",
            )
            .unwrap();
        let ids = (0..n)
            .map(|_| {
                s.insert_take_with_evaluation(
                    &NewTake {
                        segment: &seg,
                        recorded_at: "now",
                        practice_day: "d",
                        mode: "cold",
                        guidance: Guidance::None,
                        target_bpm: 90.0,
                        source: "t",
                    },
                    &RawTake::default(),
                    &tests::eval_record(),
                )
                .unwrap()
                .0
            })
            .collect();
        (s, ids)
    }

    fn review(take_id: i64, rating: &str) -> ReviewRow {
        ReviewRow {
            take_id,
            evaluation_id: take_id,
            created_at: "now".into(),
            rating: rating.into(),
            events: "[]".into(),
            disputed: "[]".into(),
            missed: "[]".into(),
            held_out: false,
        }
    }

    #[test]
    fn grade_corrections_are_the_latest_review_that_differs() {
        let (s, ids) = store_with_takes(3);
        // Each take evaluated again, graded Hard; the reviews are of that.
        let shown = "hard";
        let graded: Vec<i64> = ids
            .iter()
            .map(|&id| {
                let mut e = tests::eval_record();
                e.rating = Some(shown.into());
                s.insert_evaluation(id, &e).unwrap()
            })
            .collect();
        let review = |i: usize, rating: &str| ReviewRow {
            evaluation_id: graded[i],
            ..review(ids[i], rating)
        };
        assert!(s.grade_corrections().unwrap().is_empty());
        // A review that keeps the shown grade corrects nothing.
        s.insert_review(&review(0, shown)).unwrap();
        s.insert_review(&review(1, "good")).unwrap();
        s.insert_review(&review(2, "good")).unwrap();
        // Undone: back to the shown grade.
        s.insert_review(&review(2, "Hard")).unwrap();
        let c = s.grade_corrections().unwrap();
        assert_eq!(c.len(), 1);
        assert_eq!(c[&ids[1]], "good");
    }

    #[test]
    fn reviews_keep_the_latest_snapshot_and_hold_out_every_fourth_take() {
        let (s, ids) = store_with_takes(5);
        let mut held = Vec::new();
        for &id in &ids {
            held.push(s.insert_review(&review(id, "good")).unwrap());
        }
        assert_eq!(held, [false, false, false, true, false]);
        // A correction appends a snapshot and keeps the held-out decision.
        assert!(s.insert_review(&review(ids[3], "hard")).unwrap());
        assert!(!s.insert_review(&review(ids[0], "again")).unwrap());
        assert_eq!(s.review(ids[0]).unwrap().unwrap().rating, "again");
        let all = s.reviews().unwrap();
        assert_eq!(
            all.iter()
                .map(|r| (r.take_id, r.rating.as_str()))
                .collect::<Vec<_>>(),
            [
                (ids[0], "again"),
                (ids[1], "good"),
                (ids[2], "good"),
                (ids[3], "hard"),
                (ids[4], "good")
            ]
        );
        assert!(s.review(999).unwrap().is_none());
        assert!(s.conn.execute("DELETE FROM take_reviews", []).is_err());
        assert!(s
            .conn
            .execute("UPDATE take_reviews SET rating = 'easy'", [])
            .is_err());
    }

    #[test]
    fn reviewing_a_labelled_take_keeps_its_labels_held_out_decision() {
        let (s, ids) = store_with_takes(5);
        // Three reviewed takes: the next review would hold its take out.
        for &id in &ids[..3] {
            assert!(!s.insert_review(&review(id, "good")).unwrap());
        }
        // Take 3 was labelled blind into the tuning set, take 4 held out.
        s.conn
            .execute(
                "INSERT INTO player_labels (take_id, created_at, rating, events, held_out) VALUES (?1, 'now', 'good', '[]', 0), (?2, 'now', 'good', '[]', 1)",
                params![ids[3], ids[4]],
            )
            .unwrap();
        assert!(!s.insert_review(&review(ids[3], "hard")).unwrap());
        assert!(s.insert_review(&review(ids[4], "hard")).unwrap());
        assert!(s.insert_review(&review(ids[4], "again")).unwrap());
    }

    #[test]
    fn every_fourth_label_is_held_out() {
        let mut s = Store::open_in_memory().unwrap();
        s.put_score("abc", "T", None, "<x/>", "now").unwrap();
        let (seg, _) = s
            .put_segment(
                &NewSegment {
                    item_type: ItemType::Segment,
                    parent_id: None,
                    score_revision: "abc",
                    name: "A",
                    spec: "1",
                    unfolded_start: 0,
                    unfolded_end: 0,
                    target_bpm: 90.0,
                    hands: Hands::Both,
                    tempo_percent: 100,
                    parser_version: score::PARSER_VERSION,
                    unfolded_bars: None,
                },
                "now",
            )
            .unwrap();
        let held: Vec<bool> = (0..8)
            .map(|_| {
                let (id, _) = s
                    .insert_take_with_evaluation(
                        &NewTake {
                            segment: &seg,
                            recorded_at: "now",
                            practice_day: "d",
                            mode: "cold",
                            guidance: Guidance::None,
                            target_bpm: 90.0,
                            source: "t",
                        },
                        &RawTake::default(),
                        &tests::eval_record(),
                    )
                    .unwrap();
                s.insert_label(id, "good", "[]", "now").unwrap()
            })
            .collect();
        assert_eq!(held, [false, false, false, true, false, false, false, true]);
    }

    #[test]
    fn future_schema_version_is_rejected_without_mutating_the_database() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("future.sqlite3");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 INSERT INTO meta VALUES ('schema_version', '99');",
            )
            .unwrap();
        }
        let err = Store::open(&path).err().unwrap();
        assert!(err.to_string().contains("schema version 99"), "{err}");
        // Only the original `meta` table should exist; no tables or triggers added.
        let objects: Vec<String> = {
            let conn = Connection::open(&path).unwrap();
            let mut st = conn
                .prepare("SELECT name FROM sqlite_master ORDER BY name")
                .unwrap();
            st.query_map([], |r| r.get(0))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap()
        };
        assert_eq!(objects, ["meta", "sqlite_autoindex_meta_1"]);
    }

    #[test]
    fn file_store_uses_wal_and_aggregates_segment_stats() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("log.sqlite3");
        let mut s = Store::open(&path).unwrap();
        let mode: String = s
            .conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode.to_ascii_lowercase(), "wal");

        s.put_score("rev1", "Piece 1", None, "<x/>", "now").unwrap();
        assert_eq!(
            s.score_titles().unwrap().get("rev1").map(String::as_str),
            Some("Piece 1")
        );

        let (seg, _) = s
            .put_segment(
                &NewSegment {
                    item_type: ItemType::Segment,
                    parent_id: None,
                    score_revision: "rev1",
                    name: "A",
                    spec: "1",
                    unfolded_start: 0,
                    unfolded_end: 0,
                    target_bpm: 90.0,
                    hands: Hands::Both,
                    tempo_percent: 100,
                    parser_version: score::PARSER_VERSION,
                    unfolded_bars: None,
                },
                "now",
            )
            .unwrap();
        assert!(s.segment_take_stats().unwrap().is_empty());

        let nt = NewTake {
            segment: &seg,
            recorded_at: "now",
            practice_day: "2026-12-07",
            mode: "cold",
            guidance: Guidance::None,
            target_bpm: 90.0,
            source: "live",
        };
        let (t1, _) = s
            .insert_take_with_evaluation(&nt, &RawTake::default(), &tests::eval_record())
            .unwrap();
        let mut graded = tests::eval_record();
        graded.rating = Some("hard".into());
        graded.ungraded_reason = None;
        let (t2, e2) = s
            .insert_take_with_evaluation(&nt, &RawTake::default(), &graded)
            .unwrap();
        // Append a newer evaluation replacing e2.
        let mut newer = graded.clone();
        newer.replaces = Some(e2);
        newer.rating = Some("good".into());
        s.insert_evaluation(t2, &newer).unwrap();

        let row = s.take_row(t1).unwrap();
        assert_eq!(row.id, t1);
        assert_eq!(row.segment_id, seg.id);

        let stats = s.segment_take_stats().unwrap();
        assert_eq!(
            stats.get(&seg.id),
            Some(&SegmentTakeStats {
                takes: 2,
                last_take: Some(t2),
                last_grade: Some("good".into()),
            })
        );
    }

    #[test]
    fn a_reader_reads_what_the_writer_saved_and_cannot_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("log.sqlite3");
        // A log no writer has opened is refused.
        std::fs::write(&path, b"").unwrap();
        assert!(Store::open_reader(&path).is_err());
        std::fs::remove_file(&path).unwrap();

        let w = Store::open(&path).unwrap();
        let r = Store::open_reader(&path).unwrap();
        w.put_score("rev1", "Piece 1", None, "<x/>", "now").unwrap();
        assert_eq!(r.score_xml("rev1").unwrap(), "<x/>");
        assert!(r.put_score("rev2", "Piece 2", None, "<y/>", "now").is_err());
        assert!(r.set_profile_name("Ann").is_err());
        assert_eq!(w.profile_name().unwrap(), None);
    }
}

#[cfg(test)]
mod items {
    use super::*;

    fn with_segment() -> (Store, SegmentRow) {
        let s = Store::open_in_memory().unwrap();
        s.put_score("abc", "T", None, "<x/>", "now").unwrap();
        let (seg, _) = s
            .put_segment(
                &NewSegment {
                    item_type: ItemType::Segment,
                    parent_id: None,
                    score_revision: "abc",
                    name: "A",
                    spec: "1-2",
                    unfolded_start: 0,
                    unfolded_end: 1,
                    target_bpm: 90.0,
                    hands: Hands::Both,
                    tempo_percent: 100,
                    parser_version: score::PARSER_VERSION,
                    unfolded_bars: None,
                },
                "now",
            )
            .unwrap();
        (s, seg)
    }

    fn variant(s: &Store, parent: i64, hands: Hands, pct: u32) -> SegmentRow {
        s.put_segment(
            &NewSegment {
                item_type: ItemType::Segment,
                parent_id: Some(parent),
                score_revision: "abc",
                name: "ignored",
                spec: "1-2",
                unfolded_start: 0,
                unfolded_end: 1,
                target_bpm: 1.0,
                hands,
                tempo_percent: pct,
                parser_version: score::PARSER_VERSION,
                unfolded_bars: None,
            },
            "now",
        )
        .unwrap()
        .0
    }

    #[test]
    fn settings_change_an_item_but_not_its_revision() {
        let (s, seg) = with_segment();
        let rh = variant(&s, seg.id, Hands::Right, 80);
        assert_eq!(
            (rh.name.as_str(), rh.target_bpm),
            ("A, right hand at 80%", 72.0)
        );

        s.set_item(
            seg.id,
            &Setting::Name("Opening".into()),
            SettingSource::Player,
            "later",
        )
        .unwrap();
        s.set_item(
            seg.id,
            &Setting::TargetBpm(100.0),
            SettingSource::Player,
            "later",
        )
        .unwrap();
        let now = s.segment(seg.id).unwrap();
        assert_eq!((now.name.as_str(), now.target_bpm), ("Opening", 100.0));
        assert_eq!(now.revision, seg.revision);
        // The variant follows its segment.
        let rh = s.segment(rh.id).unwrap();
        assert_eq!(
            (rh.name.as_str(), rh.target_bpm),
            ("Opening, right hand at 80%", 80.0)
        );
        assert_eq!(s.segments().unwrap()[1], rh);
        assert_eq!(
            s.setting_source(seg.id, "name").unwrap().as_deref(),
            Some("player")
        );
        assert_eq!(s.setting_source(seg.id, "archived").unwrap(), None);

        // A variant's name and tempo cannot be set; bad values are refused.
        assert!(s
            .set_item(rh.id, &Setting::TargetBpm(60.0), SettingSource::Player, "x")
            .is_err());
        assert!(s
            .set_item(seg.id, &Setting::TargetBpm(0.0), SettingSource::Player, "x")
            .is_err());
        assert!(s
            .set_item(
                seg.id,
                &Setting::Name("  ".into()),
                SettingSource::Player,
                "x"
            )
            .is_err());
        assert!(s
            .set_item(999, &Setting::Archived(true), SettingSource::Player, "x")
            .is_err());
    }

    #[test]
    fn archiving_a_segment_archives_its_variants_and_can_be_undone() {
        let (s, seg) = with_segment();
        let lh = variant(&s, seg.id, Hands::Left, 60);
        s.set_item(seg.id, &Setting::Archived(true), SettingSource::Player, "x")
            .unwrap();
        assert!(s.segments().unwrap().iter().all(|r| r.archived));
        s.set_item(
            seg.id,
            &Setting::Archived(false),
            SettingSource::Player,
            "y",
        )
        .unwrap();
        assert!(!s.segment(lh.id).unwrap().archived);
        // A variant cannot come back while its segment is archived.
        s.set_item(seg.id, &Setting::Archived(true), SettingSource::Player, "x")
            .unwrap();
        let err = s
            .set_item(lh.id, &Setting::Archived(false), SettingSource::Player, "x")
            .unwrap_err();
        assert!(
            err.to_string().contains("restore that segment first"),
            "{err}"
        );
        s.set_item(
            seg.id,
            &Setting::Archived(false),
            SettingSource::Player,
            "y",
        )
        .unwrap();
        // A variant can be put away alone.
        s.set_item(lh.id, &Setting::Archived(true), SettingSource::Player, "z")
            .unwrap();
        assert!(s.segment(lh.id).unwrap().archived);
        assert!(!s.segment(seg.id).unwrap().archived);
        // Nothing was deleted or rewritten.
        assert!(s.conn.execute("DELETE FROM item_settings", []).is_err());
        assert!(s
            .conn
            .execute("UPDATE items SET parent_id = NULL", [])
            .is_err());
    }

    #[test]
    fn other_item_types_hash_apart_from_segments() {
        let (s, seg) = with_segment();
        let (chain, made) = s
            .put_segment(
                &NewSegment {
                    item_type: ItemType::Chain,
                    parent_id: None,
                    score_revision: "abc",
                    name: "Whole piece",
                    spec: "1-2",
                    unfolded_start: 0,
                    unfolded_end: 1,
                    target_bpm: 90.0,
                    hands: Hands::Both,
                    tempo_percent: 100,
                    parser_version: score::PARSER_VERSION,
                    unfolded_bars: None,
                },
                "now",
            )
            .unwrap();
        assert!(made);
        assert_eq!(chain.item_type, ItemType::Chain);
        assert_ne!(chain.revision, seg.revision);
        assert_eq!(
            "skill_node".parse::<ItemType>().unwrap(),
            ItemType::SkillNode
        );
        assert!("phrase".parse::<ItemType>().is_err());

        s.add_prerequisite(chain.id, seg.id, "now").unwrap();
        s.add_prerequisite(chain.id, seg.id, "again").unwrap();
        assert_eq!(s.prerequisites(chain.id).unwrap(), [seg.id]);
        assert!(
            s.add_prerequisite(seg.id, chain.id, "now").is_err(),
            "a cycle"
        );
        assert!(s.add_prerequisite(seg.id, seg.id, "now").is_err());
    }

    #[test]
    fn pieces_are_added_once() {
        let s = Store::open_in_memory().unwrap();
        s.put_score("abc", "T", None, "<x/>", "now").unwrap();
        assert!(
            s.piece("abc").unwrap().is_none(),
            "a stored score is not a piece"
        );
        let (p, added) = s.put_piece("abc", "now").unwrap();
        assert!(added);
        let (again, added) = s.put_piece("abc", "later").unwrap();
        assert!(!added);
        assert_eq!(again, p);
        assert!(s.put_piece("nope", "now").is_err());
    }

    #[test]
    fn a_piece_is_paused_until_the_player_sets_its_status() {
        let s = Store::open_in_memory().unwrap();
        s.put_score("abc", "T", None, "<x/>", "now").unwrap();
        let (p, _) = s.put_piece("abc", "now").unwrap();
        assert_eq!(p.status, PieceStatus::Paused);
        assert!(s
            .set_piece_status(p.id, PieceStatus::Active, SettingSource::Player, "t1")
            .unwrap());
        assert!(
            !s.set_piece_status(p.id, PieceStatus::Active, SettingSource::Player, "t2")
                .unwrap(),
            "no change, nothing appended"
        );
        assert_eq!(s.piece("abc").unwrap().unwrap().status, PieceStatus::Active);
        s.set_piece_status(p.id, PieceStatus::Maintaining, SettingSource::Player, "t3")
            .unwrap();
        assert_eq!(s.pieces().unwrap()[0].status, PieceStatus::Maintaining);
        let rows: i64 = s
            .conn
            .query_row("SELECT COUNT(*) FROM piece_settings", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 2);
        assert!(s
            .set_piece_status(99, PieceStatus::Active, SettingSource::Player, "t")
            .is_err());
        assert!(s.conn.execute("DELETE FROM piece_settings", []).is_err());
        assert!(s
            .conn
            .execute("UPDATE piece_settings SET value = 'paused'", [])
            .is_err());
        assert_eq!("maintaining".parse(), Ok(PieceStatus::Maintaining));
        assert!("busy".parse::<PieceStatus>().is_err());
    }

    #[test]
    fn pieces_of_a_version_6_log_are_paused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v6.sqlite3");
        {
            let s = Store::open(&path).unwrap();
            s.put_score("abc", "T", None, "<x/>", "now").unwrap();
            s.put_piece("abc", "now").unwrap();
            // As a log of version 6 was: no piece settings yet.
            s.conn
                .execute_batch(
                    "DROP TABLE piece_settings;
                     UPDATE meta SET value = '6' WHERE key = 'schema_version';",
                )
                .unwrap();
        }
        let s = Store::open(&path).unwrap();
        let p = s.piece("abc").unwrap().unwrap();
        assert_eq!(p.status, PieceStatus::Paused);
        s.set_piece_status(p.id, PieceStatus::Active, SettingSource::Player, "t")
            .unwrap();
        assert_eq!(s.pieces().unwrap()[0].status, PieceStatus::Active);
        let v: String = s
            .conn
            .query_row(
                "SELECT value FROM meta WHERE key='schema_version'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(v, "7");
    }

    #[test]
    fn takes_keep_their_guidance_and_refuse_unknown_modes() {
        let (mut s, seg) = with_segment();
        let take = |mode, guidance| NewTake {
            segment: &seg,
            recorded_at: "2026-12-01T10:00:00+00:00",
            practice_day: "2026-12-01",
            mode,
            guidance,
            target_bpm: 90.0,
            source: "live",
        };
        let raw = RawTake {
            device: None,
            messages: vec![],
            end_us: 0,
            capture_failure: None,
        };
        let record = tests::eval_record();
        let (id, _) = s
            .insert_take_with_evaluation(&take("practice", Guidance::Wait), &raw, &record)
            .unwrap();
        assert_eq!(s.take_row(id).unwrap().guidance, Guidance::Wait);
        assert!(!s.take_exposures(None).unwrap()[0].reached_end);
        // Whether a take reached its end is read from its latest metrics.
        let mut finished = tests::eval_record();
        finished.metrics = r#"{"reached_end":true,"notes_expected":3}"#.into();
        s.insert_evaluation(id, &finished).unwrap();
        assert!(s.take_exposures(None).unwrap()[0].reached_end);
        assert_eq!(s.take_exposures(None).unwrap()[0].guidance, Guidance::Wait);
        assert!(s
            .insert_take_with_evaluation(&take("warm", Guidance::None), &raw, &record)
            .is_err());
        assert_eq!(s.takes(None).unwrap().len(), 1);
        assert_eq!("metronome".parse(), Ok(Guidance::Metronome));
        assert!("loud".parse::<Guidance>().is_err());
    }

    #[test]
    fn chains_are_chain_items_and_whole_pieces_with_parts() {
        let (s, seg) = with_segment();
        let define = |item_type, start, end| {
            s.put_segment(
                &NewSegment {
                    item_type,
                    parent_id: None,
                    score_revision: "abc",
                    name: "x",
                    spec: "x",
                    unfolded_start: start,
                    unfolded_end: end,
                    target_bpm: 90.0,
                    hands: Hands::Both,
                    tempo_percent: 100,
                    parser_version: score::PARSER_VERSION,
                    unfolded_bars: None,
                },
                "now",
            )
            .unwrap()
            .0
        };
        let other = define(ItemType::Segment, 2, 3);
        let chain = define(ItemType::Chain, 0, 3);
        // A whole piece defined as a segment, before chains existed.
        let legacy = define(ItemType::Segment, 0, 4);
        let lone = define(ItemType::Chain, 0, 5);
        assert!(s.chains().unwrap().keys().eq([&chain.id, &lone.id]));
        for parent in [chain.id, legacy.id] {
            s.add_prerequisite(parent, other.id, "now").unwrap();
            s.add_prerequisite(parent, seg.id, "now").unwrap();
        }
        // A variant with a prerequisite is not a chain.
        let rh = variant(&s, seg.id, Hands::Right, 100);
        s.add_prerequisite(rh.id, other.id, "now").unwrap();
        let chains = s.chains().unwrap();
        assert_eq!(
            chains.into_iter().collect::<Vec<_>>(),
            [
                (chain.id, vec![seg.id, other.id]),
                (legacy.id, vec![seg.id, other.id]),
                (lone.id, vec![]),
            ]
        );
        assert_eq!(s.segment(legacy.id).unwrap().item_type, ItemType::Segment);
    }
}
