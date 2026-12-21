//! The tables, their append-only triggers, and opening a log: creating
//! it, or upgrading an older one in place.

use crate::{Store, SCHEMA_VERSION};
use anyhow::{anyhow, bail, Context, Result};
use rusqlite::{Connection, OptionalExtension};
use std::path::Path;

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

CREATE INDEX IF NOT EXISTS items_by_parent ON items(parent_id);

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

CREATE INDEX IF NOT EXISTS segments_by_score ON segments(score_revision);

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
-- Version 8: a segment's takes, a score's segments, and an item's variants,
-- without a scan.
CREATE INDEX IF NOT EXISTS takes_by_segment ON takes(segment_id);
CREATE INDEX IF NOT EXISTS evaluations_by_take ON evaluations(take_id);

-- The player's own judgement of a take, given before seeing the report
-- (milestone 1 validation, with the CLI's former --label). No longer
-- written; kept so that older logs open as they are.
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
-- validation a report left alone was saved as agreeing, and disputed,
-- missed and held_out were filled in; now only grade corrections are saved,
-- with those left empty.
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

-- Each milestone 1 validation run, so it is visible when held-out takes
-- were opened and with which acceptance thresholds. No longer written;
-- kept so that older logs open as they are.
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

    /// The log's schema version, if it has one yet.
    fn schema_version(conn: &Connection) -> Result<Option<String>> {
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
                "SELECT value FROM meta WHERE key = 'schema_version'",
                [],
                |r| r.get(0),
            )
            .optional()?)
    }

    fn check_supported(version: Option<&str>) -> Result<()> {
        match version {
            None | Some("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8") => Ok(()),
            Some(v) => Err(anyhow!(
                "database schema version {v} is not supported (expected {SCHEMA_VERSION})"
            )),
        }
    }

    fn init(mut conn: Connection) -> Result<Store> {
        // The CLI and the desktop app may use one log at the same time.
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        // Check the schema version before making any changes, so an older
        // binary never mutates a database created by a newer schema.
        let version = Self::schema_version(&conn)?;
        Self::check_supported(version.as_deref())?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
        let current = SCHEMA_VERSION.to_string();
        // A log already at this version has its tables, indexes and
        // triggers: nothing to make or migrate.
        if version.as_deref() == Some(current.as_str()) {
            return Ok(Store { conn });
        }
        // Take the write lock before reading the version again, so that two
        // programs opening one old log do not both migrate it.
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let version = Self::schema_version(&tx)?;
        Self::check_supported(version.as_deref())?;
        if version.as_deref() == Some(current.as_str()) {
            drop(tx);
            return Ok(Store { conn });
        }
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
}
