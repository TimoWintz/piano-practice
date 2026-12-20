//! Fixtures for the desktop app's browser preview and UI tests: real
//! segment views and saved takes, made with the same code the app calls.
//! This test fails when `apps/desktop/test/fixtures.json` is out of date;
//! rewrite it with `UPDATE_FIXTURES=1 cargo test -p practice --test ui_fixtures`.

use practice::app::{take_result, Saved};
use practice::pipeline::{save_take, TakeSettings};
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
    // As `piano import` adds it.
    st.put_piece(&s.revision, "fixture").unwrap();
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

/// When the fixtures' takes are said to be recorded, whenever they are
/// written, so that writing them twice gives the same file.
const RECORDED_AT: &str = "2026-12-10T06:32:06+00:00";
const PRACTICE_DAY: &str = "2026-12-10";

/// The pieces the preview lists without having added them. Their segments
/// are in the fixtures too, after the others', so that adding one in the
/// preview gives it the segments the app would.
const PREVIEWED: [&str; 2] = ["schumann-op68-1", "bartok-for-children-1"];

fn ui_fixtures() -> String {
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
                guidance: store::Guidance::None,
                source: "fixture".into(),
                ..Default::default()
            },
        )
        .unwrap();
        // As the window gets them.
        takes.push(json!({
            "segment": segment,
            "saved": Saved::from(&saved),
            "result": take_result(&st, saved.take_id).unwrap(),
        }));
    }
    practice::variants::ensure_variants(&st).unwrap();
    let first = added.iter().find(|s| s.bars == "1-4").unwrap().id;
    let mut bases = vec![first, five_to_eight, five, repeat];
    for p in repertoire::pick(&PREVIEWED.map(String::from), false).unwrap() {
        bases.extend(repertoire::add_piece(&st, &p).unwrap().iter().map(|s| s.id));
    }
    // Each of these segments with its hand and tempo variants.
    let groups: Vec<_> = bases.iter().map(|id| st.segment(*id).unwrap()).collect();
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
    // them, without the parts their segments' views already gave.
    let previews: serde_json::Map<_, _> = PREVIEWED
        .iter()
        .map(|id| {
            let mut v = serde_json::to_value(piece_view(id).unwrap()).unwrap();
            let o = v.as_object_mut().unwrap();
            let shared = &scores[o["title"].as_str().unwrap()];
            for key in ["xml", "notes", "score_bars"] {
                assert_eq!(o.remove(key).as_ref(), shared.get(key), "{id}: {key}");
            }
            (id.to_string(), v)
        })
        .collect();
    // The library as the window gets it, with the repertoire cut down to
    // the pieces above; the preview adds its own takes and profiles, and
    // shows the previewed pieces as not added until they are.
    let mut library = practice::app::library(
        &st,
        &practice::catalogue::catalogue().unwrap(),
        String::new(),
        String::new(),
    )
    .unwrap();
    let keep = ["schumann-op68-18", PREVIEWED[0], PREVIEWED[1]];
    library
        .pieces
        .retain(|p| p.id.as_deref().is_none_or(|id| keep.contains(&id)));
    // Only the segments it has views of.
    let viewed: Vec<i64> = segments
        .iter()
        .map(|v| v["segment_id"].as_i64().unwrap())
        .collect();
    for p in &mut library.pieces {
        p.groups.retain(|g| viewed.contains(&g.id));
    }
    library.tags = practice::catalogue::tag_counts(&library.pieces);
    library.levels = practice::catalogue::levels(&library.pieces);
    let mut text = serde_json::to_string(
        &json!({ "scores": scores, "segments": segments, "takes": takes, "previews": previews, "library": library }),
    )
    .unwrap()
        + "\n";
    // The takes were saved now: say they were saved at a fixed time. Every
    // time first, then every day, which starts each time: a day replaced
    // first would hide a later take's time, if it was saved a second after.
    for (now, fixed) in [("recorded_at", RECORDED_AT), ("practice_day", PRACTICE_DAY)] {
        for t in &takes {
            text = text.replace(t["result"]["take"][now].as_str().unwrap(), fixed);
        }
    }
    text
}

#[test]
fn ui_fixtures_are_current() {
    let path = root().join("apps/desktop/test/fixtures.json");
    let want = ui_fixtures();
    if std::env::var_os("UPDATE_FIXTURES").is_some() {
        std::fs::write(&path, want).unwrap();
        return;
    }
    let have = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        have == want,
        "apps/desktop/test/fixtures.json is out of date; rewrite it with \
         `UPDATE_FIXTURES=1 cargo test -p practice --test ui_fixtures`"
    );
}
