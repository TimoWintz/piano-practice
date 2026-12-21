//! Items, their settings and variants, pieces, and chains.

mod common;

use common::*;
use midi_io::RawTake;
use store::*;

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
    assert!(s.raw().execute("DELETE FROM item_settings", []).is_err());
    assert!(s
        .raw()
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
    let s = Log::new();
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
        .raw()
        .query_row("SELECT COUNT(*) FROM piece_settings", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 2);
    assert!(s
        .set_piece_status(99, PieceStatus::Active, SettingSource::Player, "t")
        .is_err());
    assert!(s.raw().execute("DELETE FROM piece_settings", []).is_err());
    assert!(s
        .raw()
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
        raw(&path)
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
fn version_7_log_gains_its_indexes_and_reads_through_them() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v7.sqlite3");
    {
        let _s = Store::open(&path).unwrap();
        // As a log of version 7 was: no indexes on a segment's takes, a
        // score's segments, or an item's variants.
        raw(&path)
            .execute_batch(
                "DROP INDEX takes_by_segment;
                 DROP INDEX segments_by_score;
                 DROP INDEX items_by_parent;
                 UPDATE meta SET value = '7' WHERE key = 'schema_version';",
            )
            .unwrap();
    }
    let s = Store::open(&path).unwrap();
    let conn = raw(&path);
    let plan = |sql: &str| -> String {
        let mut st = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let rows = st.query_map([], |r| r.get::<_, String>(3)).unwrap();
        rows.map(Result::unwrap).collect::<Vec<_>>().join("; ")
    };
    assert!(plan("SELECT id FROM takes WHERE segment_id = 1").contains("takes_by_segment"));
    assert!(
        plan("SELECT id FROM segments WHERE score_revision = 'x'").contains("segments_by_score")
    );
    assert!(plan("SELECT id FROM items WHERE parent_id = 1").contains("items_by_parent"));
    // Opened again at this version: nothing is made or migrated.
    drop(conn);
    drop(s);
    let _s = Store::open(&path).unwrap();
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
fn takes_keep_their_mode_and_guidance() {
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
    let record = eval_record();
    let (id, _) = s
        .insert_take_with_evaluation(&take(TakeMode::Practice, Guidance::Wait), &raw, &record)
        .unwrap();
    assert_eq!(s.take_row(id).unwrap().guidance, Guidance::Wait);
    assert_eq!(s.take_row(id).unwrap().mode, TakeMode::Practice);
    assert!(!s.take_exposures(None).unwrap()[0].reached_end);
    // Whether a take reached its end is read from its latest metrics.
    let mut finished = eval_record();
    finished.metrics = r#"{"reached_end":true,"notes_expected":3}"#.into();
    s.insert_evaluation(id, &finished).unwrap();
    assert!(s.take_exposures(None).unwrap()[0].reached_end);
    assert_eq!(s.take_exposures(None).unwrap()[0].guidance, Guidance::Wait);
    assert_eq!(s.takes(None).unwrap().len(), 1);
    assert!("warm".parse::<TakeMode>().is_err());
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
