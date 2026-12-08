//! Fixtures for the desktop app's browser preview and UI tests: real
//! segment views and saved takes, made with the same code the app calls.
//! Rewrite them with
//! `cargo test -p practice --test ui_fixtures -- --ignored`.

use practice::pipeline::{save_take, TakeSettings};
use practice::report::{render, ReportContext};
use practice::view::{piece_view, segment_view};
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
            item_type: store::ItemType::Segment,
            parent_id: None,
            score_revision: &s.revision,
            name,
            spec: bars,
            unfolded_start: seg.start,
            unfolded_end: seg.end,
            target_bpm: bpm,
            hands: score::Hands::Both,
            tempo_percent: 100,
            parser_version: s.parser_version,
            unfolded_bars: Some(&seg.bars_key(&s)),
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
    let piece = repertoire::pick(&["schumann-op68-18".into()], false).unwrap();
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
            "apps/desktop/test/takes/schumann-op68-18-5-8.json",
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
    practice::variants::ensure_variants(&st).unwrap();
    let first = added.iter().find(|s| s.bars == "1-4").unwrap().id;
    // Each of these segments with its hand and tempo variants.
    let groups: Vec<_> = [first, five_to_eight, five, repeat]
        .iter()
        .map(|id| st.segment(*id).unwrap())
        .collect();
    let rows = st.segments().unwrap();
    let mut segments = Vec::new();
    let mut scores = serde_json::Map::new();
    for g in &groups {
        for r in rows.iter().filter(|r| {
            r.score_revision == g.score_revision
                && (r.unfolded_start, r.unfolded_end) == (g.unfolded_start, g.unfolded_end)
        }) {
            // The score's own parts are written once per title; the
            // preview puts them back (test/mock.ts).
            let mut v = serde_json::to_value(segment_view(&st, r.id).unwrap()).unwrap();
            let o = v.as_object_mut().unwrap();
            let title = o["title"].as_str().unwrap().to_string();
            let mut shared = serde_json::Map::new();
            for key in ["xml", "notes", "score_bars", "unfolded"] {
                shared.insert(key.into(), o.remove(key).unwrap());
            }
            scores.entry(title).or_insert(shared.into());
            segments.push(v);
        }
    }
    // Pieces the preview lists but has not added, as the window previews
    // them.
    let previews: serde_json::Map<_, _> = ["schumann-op68-1", "bartok-for-children-1"]
        .iter()
        .map(|id| {
            (
                id.to_string(),
                serde_json::to_value(piece_view(id).unwrap()).unwrap(),
            )
        })
        .collect();
    let out = root().join("apps/desktop/test/fixtures.json");
    std::fs::write(
        out,
        serde_json::to_string(&json!({ "scores": scores, "segments": segments, "takes": takes, "previews": previews }))
            .unwrap()
            + "\n",
    )
    .unwrap();
}
