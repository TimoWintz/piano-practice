//! Score revisions, and the pieces of the player's library with their
//! practice status.

use crate::{PieceStatus, SettingSource, Store};
use anyhow::{anyhow, Result};
use rusqlite::{params, OptionalExtension};

/// A piece in the player's library.
#[derive(Clone, Debug, PartialEq)]
pub struct PieceRow {
    pub id: i64,
    pub score_revision: String,
    pub added_at: String,
    /// Whether Auto schedule practises it (see [`PieceStatus`]).
    pub status: PieceStatus,
}

impl Store {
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

    /// Whether a score revision is stored in this log.
    pub fn has_score(&self, revision: &str) -> Result<bool> {
        let mut st = self
            .conn
            .prepare_cached("SELECT 1 FROM scores WHERE revision = ?1")?;
        Ok(st.query_row([revision], |_| Ok(())).optional()?.is_some())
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
}
