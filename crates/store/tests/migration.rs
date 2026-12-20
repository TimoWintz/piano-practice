//! Opening logs: the profile's own state, older schema versions upgraded
//! in place, newer ones refused, and readers.

mod common;

use common::*;
use midi_io::RawTake;
use rusqlite::{params, Connection};
use store::*;

#[test]
fn app_state_is_kept_in_meta() {
    let s = Store::open_in_memory().unwrap();
    assert_eq!(s.meta_value("skips").unwrap(), None);
    s.set_meta_value("skips", "a").unwrap();
    s.set_meta_value("skips", "b").unwrap();
    assert_eq!(s.meta_value("skips").unwrap().as_deref(), Some("b"));
    s.delete_meta_value("skips").unwrap();
    assert_eq!(s.meta_value("skips").unwrap(), None);
    s.delete_meta_value("skips").unwrap();
    assert!(s.set_meta_value("schema_version", "1").is_err());
    assert!(s.set_meta_value("profile_name", "x").is_err());
    assert!(s.delete_meta_value("schema_version").is_err());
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
    Store::open(&path).unwrap();
    // The milestone 1 tables are there for older logs.
    for table in ["player_labels", "take_reviews", "validation_runs"] {
        let n: i64 = raw(&path)
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "{table}");
    }
    let v: String = raw(&path)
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

#[test]
fn grade_corrections_are_the_latest_review_that_differs() {
    let (s, ids) = store_with_takes(3);
    // Each take evaluated again, graded Hard; the reviews are of that.
    let shown = "hard";
    let graded: Vec<i64> = ids
        .iter()
        .map(|&id| {
            let mut e = eval_record();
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
fn reviews_keep_the_latest_snapshot() {
    let (s, ids) = store_with_takes(2);
    s.insert_review(&review(ids[0], "good")).unwrap();
    s.insert_review(&review(ids[1], "good")).unwrap();
    // A correction appends a snapshot.
    s.insert_review(&review(ids[0], "again")).unwrap();
    assert_eq!(s.review(ids[0]).unwrap().unwrap().rating, "again");
    assert_eq!(s.review(ids[1]).unwrap().unwrap().rating, "good");
    assert!(s.review(999).unwrap().is_none());
    // The milestone 1 columns are left empty.
    let rest: Vec<(String, String, bool)> = s
        .raw()
        .prepare("SELECT disputed, missed, held_out FROM take_reviews")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(rest, vec![("[]".into(), "[]".into(), false); 3]);
    assert!(s.raw().execute("DELETE FROM take_reviews", []).is_err());
    assert!(s
        .raw()
        .execute("UPDATE take_reviews SET rating = 'easy'", [])
        .is_err());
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
    let mode: String = raw(&path)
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
        mode: TakeMode::Cold,
        guidance: Guidance::None,
        target_bpm: 90.0,
        source: "live",
    };
    let (t1, _) = s
        .insert_take_with_evaluation(&nt, &RawTake::default(), &eval_record())
        .unwrap();
    let mut graded = eval_record();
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
