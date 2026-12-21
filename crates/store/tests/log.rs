//! A take and its evaluation, saved and read back.

mod common;

use common::*;
use store::*;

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
                    mode: TakeMode::Cold,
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
    let (row, played) = s.take(take_id).unwrap();
    assert_eq!(played, sample_take());
    assert_eq!(row.mode, TakeMode::Cold);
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

    let err = raw(&path)
        .execute("UPDATE takes SET mode = 'practice'", [])
        .unwrap_err();
    assert!(err.to_string().contains("append-only"));
    let err = raw(&path)
        .execute("DELETE FROM evaluations", [])
        .unwrap_err();
    assert!(err.to_string().contains("append-only"));
}
