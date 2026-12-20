//! The player's reviews of takes: the grade they gave, and the corrections
//! that replace the evaluator's.

use crate::Store;
use anyhow::Result;
use rusqlite::{params, OptionalExtension};

/// A snapshot of the player's review of a take: the grade they give it.
#[derive(Clone, Debug, PartialEq)]
pub struct ReviewRow {
    pub take_id: i64,
    pub evaluation_id: i64,
    pub created_at: String,
    pub rating: String,
    /// JSON: the slips as the player sees them (annotated events).
    pub events: String,
}

impl Store {
    /// Append a snapshot of the player's review of a take. Findings
    /// disputed and slips missed, and the held-out split, were for
    /// milestone 1 validation; new reviews leave them empty.
    pub fn insert_review(&self, review: &ReviewRow) -> Result<()> {
        self.conn.execute(
            "INSERT INTO take_reviews (take_id, evaluation_id, created_at, rating, events, disputed, missed, held_out)
             VALUES (?1, ?2, ?3, ?4, ?5, '[]', '[]', 0)",
            params![
                review.take_id,
                review.evaluation_id,
                review.created_at,
                review.rating,
                review.events,
            ],
        )?;
        Ok(())
    }

    fn review_from_row(r: &rusqlite::Row) -> rusqlite::Result<ReviewRow> {
        Ok(ReviewRow {
            take_id: r.get(0)?,
            evaluation_id: r.get(1)?,
            created_at: r.get(2)?,
            rating: r.get(3)?,
            events: r.get(4)?,
        })
    }

    /// The latest review of a take.
    pub fn review(&self, take_id: i64) -> Result<Option<ReviewRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT take_id, evaluation_id, created_at, rating, events
                 FROM take_reviews WHERE take_id = ?1 ORDER BY id DESC LIMIT 1",
                [take_id],
                Self::review_from_row,
            )
            .optional()?)
    }

    /// Each take's grade as the player corrected it: the latest review of
    /// the take, where its grade differs from that of the evaluation it
    /// reviewed. A correction undone (back to the shown grade) is none.
    /// This is for scheduling, where the player's grade wins
    /// (docs/DESIGN.md).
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
}
