//! Takes with their raw MIDI, and their evaluations: what the history
//! and the learner read back.

use crate::{Guidance, Hands, SegmentRow, Store, TakeMode};
use anyhow::{anyhow, Result};
use midi_io::{CaptureFailure, RawTake, TimedMessage};
use rusqlite::{params, Connection, OptionalExtension};

#[derive(Clone, Debug, PartialEq)]
pub struct TakeRow {
    pub id: i64,
    pub segment_id: i64,
    pub score_revision: String,
    pub segment_revision: String,
    pub recorded_at: String,
    pub practice_day: String,
    pub mode: TakeMode,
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
    pub mode: TakeMode,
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

impl Store {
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
                t.mode.as_str(),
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
            mode: parse_column(r, 6)?,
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
        // One query each way, so that a segment's takes are read through
        // its index.
        let filter = if segment.is_some() {
            "WHERE segment_id = ?1"
        } else {
            ""
        };
        let sql = format!("SELECT {} FROM takes {filter} ORDER BY id", Self::TAKE_COLS);
        let mut st = self.conn.prepare_cached(&sql)?;
        let rows = match segment {
            Some(id) => st.query_map([id], Self::take_from_row)?,
            None => st.query_map([], Self::take_from_row)?,
        };
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The grade and cold-review decision of each of a segment's takes, by
    /// its latest evaluation, without reading the rest of the evaluation.
    pub fn take_grades(&self, segment: i64) -> Result<std::collections::HashMap<i64, TakeGrade>> {
        self.grades_where("t.segment_id = ?1", segment)
    }

    /// [`Store::take_grades`] for one take, if it has an evaluation.
    pub fn take_grade(&self, take: i64) -> Result<Option<TakeGrade>> {
        Ok(self.grades_where("t.id = ?1", take)?.remove(&take))
    }

    fn grades_where(
        &self,
        filter: &str,
        arg: i64,
    ) -> Result<std::collections::HashMap<i64, TakeGrade>> {
        let mut st = self.conn.prepare_cached(&format!(
            "SELECT t.id, e.rating, e.cold_review
             FROM takes t
             JOIN evaluations e ON e.id = (SELECT MAX(id) FROM evaluations WHERE take_id = t.id)
             WHERE {filter}"
        ))?;
        let rows = st.query_map([arg], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                TakeGrade {
                    rating: r.get(1)?,
                    cold_review: r.get(2)?,
                },
            ))
        })?;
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
        // One query each way, so that one day's takes are read through
        // `takes_by_day`.
        let filter = if day.is_some() {
            "WHERE t.score_revision = ?1 AND t.practice_day = ?2"
        } else {
            ""
        };
        let sql = format!(
            "SELECT t.id, t.segment_id, t.score_revision, t.practice_day, t.recorded_at, t.mode, t.guidance,
                    s.hands, e.passages, e.rating,
                    COALESCE(json_extract(e.metrics, '$.reached_end'), 0)
             FROM takes t
             JOIN segments s ON s.id = t.segment_id
             JOIN evaluations e ON e.id = (SELECT MAX(id) FROM evaluations WHERE take_id = t.id)
             {filter}
             ORDER BY t.id"
        );
        let mut st = self.conn.prepare_cached(&sql)?;
        let read = |r: &rusqlite::Row| {
            Ok(TakeExposure {
                take_id: r.get(0)?,
                segment_id: r.get(1)?,
                score_revision: r.get(2)?,
                practice_day: r.get(3)?,
                recorded_at: r.get(4)?,
                mode: parse_column(r, 5)?,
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
        };
        let rows = match day {
            Some((rev, d)) => st.query_map(params![rev, d], read)?,
            None => st.query_map([], read)?,
        };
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

/// A take's grade and cold-review decision, by its latest evaluation (see
/// [`Store::take_grades`]).
#[derive(Clone, Debug, PartialEq)]
pub struct TakeGrade {
    /// again/hard/good/easy, `None` if ungraded.
    pub rating: Option<String>,
    pub cold_review: bool,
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
    pub mode: TakeMode,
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

/// A text column parsed into one of the log's enums.
fn parse_column<T: std::str::FromStr<Err = String>>(
    r: &rusqlite::Row,
    i: usize,
) -> rusqlite::Result<T> {
    r.get::<_, String>(i)?.parse().map_err(|e: String| {
        rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, e.into())
    })
}
