//! Fixtures for the desktop app's browser preview and UI tests: real
//! segment views and saved takes, made with the same code the app calls.
//! Rewrite them with
//! `cargo test -p practice --test ui_fixtures -- --ignored`.

use practice::pipeline::{save_take, TakeSettings};
use practice::report::{render, ReportContext};
use practice::view::segment_view;
use practice::{pipeline, repertoire};
use serde_json::json;
use std::path::{Path, PathBuf};
use store::Store;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn define(st: &Store, score: &str, bars: &str, name: &str, bpm: f64) -> i64 {
    let s = pipeline::resolve_score(st, root().join(score).to_str().unwrap()).unwrap();
    let seg = score::Segment::resolve(&s, bars).unwrap();
    st.put_segment(
        &store::NewSegment {
            score_revision: &s.revision,
            name,
            spec: bars,
            unfolded_start: seg.start,
            unfolded_end: seg.end,
            target_bpm: bpm,
        },
        "fixture",
    )
    .unwrap()
    .0
    .id
}

#[test]
#[ignore]
fn write_ui_fixtures() {
    let mut st = Store::open_in_memory().unwrap();
    let piece = repertoire::pick(&["bach-anh114".into()], false).unwrap();
    let added = repertoire::add_piece(&st, &piece[0]).unwrap();
    let five_to_eight = added.iter().find(|s| s.bars == "5-8").unwrap().id;
    let five = define(
        &st,
        "corpus/scores/five_finger_c.musicxml",
        "all",
        "Five-finger C",
        100.0,
    );
    let repeat = define(
        &st,
        "corpus/scores/repeat_endings.musicxml",
        "all",
        "Repeat with endings",
        90.0,
    );

    let mut takes = Vec::new();
    for (segment, file, cold) in [
        (
            five_to_eight,
            "apps/desktop/test/takes/bach-anh114-5-8.json",
            true,
        ),
        (five, "corpus/takes/wrong_note.json", true),
        (repeat, "corpus/takes/repeat_second_pass.json", false),
        (five, "corpus/takes/disconnect_five.json", true),
    ] {
        let raw = midi_io::RawTake::load(&root().join(file)).unwrap();
        let saved = save_take(
            &mut st,
            segment,
            raw,
            &TakeSettings {
                cold,
                guidance: "none".into(),
                source: "fixture".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let l = pipeline::load_segment(&st, segment).unwrap();
        let report = render(
            &ReportContext {
                title: l.score.title.clone(),
                segment: l.label(),
                take: Some(saved.headline()),
            },
            &saved.evaluation,
        );
        let grade = saved
            .evaluation
            .outcome
            .rating()
            .map(|r| r.to_string().to_lowercase());
        takes.push(json!({
            "segment": segment,
            "saved": {
                "take_id": saved.take_id,
                "graded": grade.is_some(),
                "cold_review": saved.cold_review,
                "cold_note": saved.cold_note,
            },
            "result": {
                "take": {
                    "id": saved.take_id, "segment_id": segment, "recorded_at": "2026-11-30T09:00:00+01:00",
                    "practice_day": "2026-11-30", "mode": if cold { "cold" } else { "practice" },
                    "guidance": "none", "target_bpm": saved.target_bpm, "grade": grade.unwrap_or("ungraded".into()),
                    "cold_review": saved.cold_review, "labelled": false,
                },
                "headline": saved.headline(),
                "evaluation": saved.evaluation,
                "report": report,
                "label": null,
            },
        }));
    }
    let first = added.iter().find(|s| s.bars == "1-4").unwrap().id;
    let segments: Vec<_> = [first, five_to_eight, five, repeat]
        .iter()
        .map(|id| segment_view(&st, *id).unwrap())
        .collect();
    let out = root().join("apps/desktop/test/fixtures.json");
    std::fs::write(
        out,
        serde_json::to_string(&json!({ "segments": segments, "takes": takes })).unwrap() + "\n",
    )
    .unwrap();
}
