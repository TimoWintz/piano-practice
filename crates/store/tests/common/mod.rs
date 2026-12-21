//! What the store's tests share: a log in a temporary file, which a second
//! connection can open to check what the store does not offer (that rows
//! cannot be changed or deleted), and sample takes and evaluations.

#![allow(dead_code)]

use midi_io::{CaptureFailure, RawTake, TimedMessage};
use rusqlite::Connection;
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use store::*;

/// A log in a temporary file.
pub struct Log {
    store: Store,
    pub path: PathBuf,
    _dir: tempfile::TempDir,
}

impl Log {
    pub fn new() -> Log {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("log.sqlite3");
        Log {
            store: Store::open(&path).unwrap(),
            path,
            _dir: dir,
        }
    }

    /// A second connection to the log, past the store's API.
    pub fn raw(&self) -> Connection {
        raw(&self.path)
    }
}

impl Deref for Log {
    type Target = Store;
    fn deref(&self) -> &Store {
        &self.store
    }
}

impl DerefMut for Log {
    fn deref_mut(&mut self) -> &mut Store {
        &mut self.store
    }
}

/// A connection to the log at `path`, past the store's API.
pub fn raw(path: &Path) -> Connection {
    Connection::open(path).unwrap()
}

pub fn sample_take() -> RawTake {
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

pub fn eval_record() -> EvaluationRecord {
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

pub fn store_with_takes(n: usize) -> (Log, Vec<i64>) {
    let mut s = Log::new();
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
                    mode: TakeMode::Cold,
                    guidance: Guidance::None,
                    target_bpm: 90.0,
                    source: "t",
                },
                &RawTake::default(),
                &eval_record(),
            )
            .unwrap()
            .0
        })
        .collect();
    (s, ids)
}

pub fn review(take_id: i64, rating: &str) -> ReviewRow {
    ReviewRow {
        take_id,
        evaluation_id: take_id,
        created_at: "now".into(),
        rating: rating.into(),
        events: "[]".into(),
    }
}

pub fn with_segment() -> (Log, SegmentRow) {
    let s = Log::new();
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

pub fn variant(s: &Store, parent: i64, hands: Hands, pct: u32) -> SegmentRow {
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
