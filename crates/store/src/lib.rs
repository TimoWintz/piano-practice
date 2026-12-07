//! Append-only SQLite event log.
//!
//! Rows are only ever inserted: triggers reject UPDATE and DELETE. A scoring
//! change appends a new evaluation that points at the take (and at the
//! evaluation it replaces). The schema is plain so it can be read from R with
//! DBI/RSQLite.

use anyhow::{anyhow, Context, Result};
use midi_io::{CaptureFailure, RawTake, TimedMessage};
use rusqlite::{params, Connection, OptionalExtension};
pub use score::Hands;
use sha2::{Digest, Sha256};
use std::path::Path;

pub const SCHEMA_VERSION: i64 = 5;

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

-- A versioned segment definition: boundaries in the unfolded score, the
-- hands it asks for and its tempo as a share of the piece's target. The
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
    unfolded_bars  TEXT                           -- NULL before version 5
);

CREATE TABLE IF NOT EXISTS takes (
    id                     INTEGER PRIMARY KEY,
    segment_id             INTEGER NOT NULL REFERENCES segments(id),
    score_revision         TEXT NOT NULL,
    segment_revision       TEXT NOT NULL,
    recorded_at            TEXT NOT NULL,
    practice_day           TEXT NOT NULL,
    mode                   TEXT NOT NULL,   -- 'cold' or 'practice'
    guidance               TEXT NOT NULL,   -- 'none' in milestone 1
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
    indirect_credit   TEXT NOT NULL    -- JSON
);

CREATE INDEX IF NOT EXISTS takes_by_day ON takes(score_revision, practice_day);
CREATE INDEX IF NOT EXISTS evaluations_by_take ON evaluations(take_id);

-- The player's own judgement of a take, given before seeing the report.
CREATE TABLE IF NOT EXISTS player_labels (
    id          INTEGER PRIMARY KEY,
    take_id     INTEGER NOT NULL UNIQUE REFERENCES takes(id),
    created_at  TEXT NOT NULL,
    rating      TEXT NOT NULL,      -- again/hard/good/easy
    events      TEXT NOT NULL,      -- JSON list of noticed slips
    held_out    INTEGER NOT NULL    -- reserved for the final check
);

-- The player's corrections of a take's report, saved without being asked:
-- a take whose report was shown and left alone agrees with the evaluator.
-- Each row is a full snapshot; the latest row of a take is the current one.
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

const APPEND_ONLY: [&str; 8] = [
    "scores",
    "segments",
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

#[derive(Clone, Debug, PartialEq)]
pub struct SegmentRow {
    pub id: i64,
    pub revision: String,
    pub score_revision: String,
    pub name: String,
    pub spec: String,
    pub unfolded_start: usize,
    pub unfolded_end: usize,
    pub target_bpm: f64,
    pub created_at: String,
    pub hands: Hands,
    /// Tempo as a percentage of the base segment's (100 for the base).
    pub tempo_percent: u32,
    /// The score reader version the segment is read with
    /// (`score::PARSER_VERSION` when it was defined; 1 before schema 5).
    pub parser_version: u32,
    /// The bars the segment covered when defined (`Segment::bars_key`);
    /// `None` for segments defined before schema 5.
    pub unfolded_bars: Option<String>,
}

impl SegmentRow {
    /// Both hands at full tempo: the segment its variants are made from.
    pub fn is_base(&self) -> bool {
        self.hands == Hands::Both && self.tempo_percent == 100
    }
}

pub struct NewSegment<'a> {
    pub score_revision: &'a str,
    pub name: &'a str,
    pub spec: &'a str,
    pub unfolded_start: usize,
    pub unfolded_end: usize,
    pub target_bpm: f64,
    pub hands: Hands,
    pub tempo_percent: u32,
    /// The score reader version `unfolded_start` and `unfolded_end` were
    /// worked out with.
    pub parser_version: u32,
    /// `Segment::bars_key` of the segment.
    pub unfolded_bars: Option<&'a str>,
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
    pub guidance: String,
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
    pub mode: &'a str,
    pub guidance: &'a str,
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

/// Content hash of a segment's boundaries within a score revision, with its
/// hands and tempo share. Both hands at 100 % hash as they did before
/// variants existed, so those segments keep their revision.
pub fn segment_revision(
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
            if !matches!(v.as_str(), "1" | "2" | "3" | "4" | "5") {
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
        // Version 5 added the score reader version and the bars covered.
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

    /// Define a segment, or return the row already defining it. A row of an
    /// earlier score reader version is kept, with its version, as long as it
    /// covers the same bars: its takes stay where they are.
    pub fn put_segment(&self, s: &NewSegment, now: &str) -> Result<(SegmentRow, bool)> {
        let revision = segment_revision(
            s.score_revision,
            s.unfolded_start,
            s.unfolded_end,
            s.hands,
            s.tempo_percent,
        );
        if let Some(existing) = self.segment_by_revision(&revision)? {
            if let (Some(had), Some(asked)) = (&existing.unfolded_bars, s.unfolded_bars) {
                if had != asked {
                    return Err(anyhow!(
                        "segment {} covers bars {had} of its score, not {asked}: the score reader changed how it unfolds the score",
                        existing.id
                    ));
                }
            }
            return Ok((existing, false));
        }
        self.conn.execute(
            "INSERT INTO segments (revision, score_revision, name, spec, unfolded_start, unfolded_end, target_bpm, created_at, hands, tempo_percent, parser_version, unfolded_bars)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![revision, s.score_revision, s.name, s.spec, s.unfolded_start as i64, s.unfolded_end as i64, s.target_bpm, now, s.hands.as_str(), s.tempo_percent, s.parser_version, s.unfolded_bars],
        )?;
        Ok((self.segment(self.conn.last_insert_rowid())?, true))
    }

    fn segment_from_row(r: &rusqlite::Row) -> rusqlite::Result<SegmentRow> {
        Ok(SegmentRow {
            id: r.get(0)?,
            revision: r.get(1)?,
            score_revision: r.get(2)?,
            name: r.get(3)?,
            spec: r.get(4)?,
            unfolded_start: r.get::<_, i64>(5)? as usize,
            unfolded_end: r.get::<_, i64>(6)? as usize,
            target_bpm: r.get(7)?,
            created_at: r.get(8)?,
            hands: r.get::<_, String>(9)?.parse().map_err(|e: String| {
                rusqlite::Error::FromSqlConversionFailure(9, rusqlite::types::Type::Text, e.into())
            })?,
            tempo_percent: r.get(10)?,
            parser_version: r.get(11)?,
            unfolded_bars: r.get(12)?,
        })
    }

    const SEGMENT_COLS: &'static str =
        "id, revision, score_revision, name, spec, unfolded_start, unfolded_end, target_bpm, created_at, hands, tempo_percent, parser_version, unfolded_bars";

    fn segment_by_revision(&self, revision: &str) -> Result<Option<SegmentRow>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {} FROM segments WHERE revision = ?1",
                    Self::SEGMENT_COLS
                ),
                [revision],
                Self::segment_from_row,
            )
            .optional()?)
    }

    pub fn segment(&self, id: i64) -> Result<SegmentRow> {
        self.conn
            .query_row(
                &format!("SELECT {} FROM segments WHERE id = ?1", Self::SEGMENT_COLS),
                [id],
                Self::segment_from_row,
            )
            .optional()?
            .ok_or_else(|| anyhow!("no segment with id {id}"))
    }

    pub fn segments(&self) -> Result<Vec<SegmentRow>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT {} FROM segments ORDER BY id",
            Self::SEGMENT_COLS
        ))?;
        let rows = st.query_map([], Self::segment_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Store a take with its first evaluation, atomically: the log never
    /// holds a take without an evaluation.
    pub fn insert_take_with_evaluation(
        &mut self,
        t: &NewTake,
        raw: &RawTake,
        e: &EvaluationRecord,
    ) -> Result<(i64, i64)> {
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
                t.guidance,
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
            guidance: r.get(7)?,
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

    /// Passages JSON of the latest evaluation of each take of this score on
    /// `day` recorded before `before_take`. Used to decide whether a take is
    /// the first contact with its material that day.
    pub fn earlier_passages(
        &self,
        score_revision: &str,
        day: &str,
        before_take: i64,
    ) -> Result<Vec<(i64, String)>> {
        let mut st = self.conn.prepare(
            "SELECT t.id, e.passages FROM takes t
             JOIN evaluations e ON e.id = (SELECT MAX(id) FROM evaluations WHERE take_id = t.id)
             WHERE t.score_revision = ?1 AND t.practice_day = ?2 AND t.id < ?3
             ORDER BY t.id",
        )?;
        let rows = st.query_map(params![score_revision, day, before_take], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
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
                        guidance: "none",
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
        assert_eq!(
            s.earlier_passages("abc", "2026-11-29", take_id + 1)
                .unwrap()
                .len(),
            1
        );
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
                [segment_revision("abc", 0, 1, Hands::Both, 100)],
            )
            .unwrap();
        }
        let s = Store::open(&path).unwrap();
        let old = s.segment(1).unwrap();
        assert_eq!((old.hands, old.tempo_percent), (Hands::Both, 100));
        // Defined before the score reader was versioned: read as version 1.
        assert_eq!(
            (old.parser_version, old.unfolded_bars.as_deref()),
            (1, None)
        );
        assert!(old.is_base());
        let new = |hands, tempo_percent| NewSegment {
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
        let (same, made) = s.put_segment(&new(Hands::Both, 100), "now").unwrap();
        assert!(!made);
        assert_eq!(same.id, 1);
        // Variants are new rows with their own revisions.
        let (rh, made) = s.put_segment(&new(Hands::Right, 60), "now").unwrap();
        assert!(made);
        assert_eq!(
            (rh.hands, rh.tempo_percent, rh.target_bpm),
            (Hands::Right, 60, 54.0)
        );
        let (slow, made) = s.put_segment(&new(Hands::Both, 60), "now").unwrap();
        assert!(made);
        assert_ne!(rh.revision, slow.revision);
        assert_ne!(slow.revision, old.revision);
        assert_eq!(s.segments().unwrap().len(), 3);
    }

    fn store_with_takes(n: usize) -> (Store, Vec<i64>) {
        let mut s = Store::open_in_memory().unwrap();
        s.put_score("abc", "T", None, "<x/>", "now").unwrap();
        let (seg, _) = s
            .put_segment(
                &NewSegment {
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
                        guidance: "none",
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
                            guidance: "none",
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
            guidance: "none",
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
}
