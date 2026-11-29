//! End-to-end checks of the `piano` binary, each step in its own process.

use std::path::{Path, PathBuf};
use std::process::Command;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn piano(db: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_piano"))
        .arg("--db")
        .arg(db)
        .args(args)
        .current_dir(repo())
        .output()
        .expect("run piano");
    let text =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), text)
}

#[test]
fn corpus_passes() {
    let dir = tempfile::tempdir().unwrap();
    let (ok, out) = piano(&dir.path().join("unused.sqlite3"), &["corpus", "corpus"]);
    assert!(ok, "{out}");
    assert!(out.contains(" 0 failed"), "{out}");
}

fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

#[test]
fn replay_after_closing_reproduces_the_live_report() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("log.sqlite3");
    let (ok, out) = piano(
        &db,
        &[
            "segment",
            "add",
            "corpus/scores/repeat_endings.musicxml",
            "all",
            "--name",
            "repeat",
        ],
    );
    assert!(ok, "{out}");

    // An error on the second pass of the repeat, then an interrupted capture.
    let (ok, live1) = piano(
        &db,
        &[
            "grade",
            "1",
            "corpus/takes/repeat_second_pass.json",
            "--cold",
            "--json",
        ],
    );
    assert!(ok, "{live1}");
    let (ok, live2) = piano(
        &db,
        &[
            "grade",
            "1",
            "corpus/takes/repeat_disconnect.json",
            "--cold",
            "--json",
        ],
    );
    assert!(ok, "{live2}");
    let live1 = json(&live1);
    let live2 = json(&live2);

    let finding = &live1["result"]["findings"][0];
    assert_eq!(finding["kind"], "wrong_note");
    assert_eq!(finding["position"]["bar"], "2");
    assert_eq!(finding["position"]["pass"], 2);
    assert_eq!(live1["cold_review"], true);
    assert_eq!(live2["result"]["outcome"]["status"], "ungraded");
    assert_eq!(live2["cold_review"], false);

    for (take, live) in [("1", &live1), ("2", &live2)] {
        let (ok, out) = piano(&db, &["replay", take, "--json"]);
        assert!(ok, "{out}");
        let replay = json(&out);
        assert_eq!(replay["identical"], true, "{out}");
        assert_eq!(
            replay["result"], live["result"],
            "replay of take {take} differs from the live report"
        );
        let (ok, shown) = piano(&db, &["show", take, "--json"]);
        assert!(ok, "{shown}");
        assert_eq!(json(&shown), live["result"]);
    }
}

#[test]
fn unsupported_notation_blocks_a_segment() {
    let dir = tempfile::tempdir().unwrap();
    let score = dir.path().join("grace.musicxml");
    std::fs::write(
        &score,
        r#"<?xml version="1.0"?><score-partwise><part-list><score-part id="P1"/></part-list><part id="P1">
<measure number="1"><attributes><divisions>1</divisions></attributes>
<note><grace/><pitch><step>D</step><octave>4</octave></pitch></note>
<note><pitch><step>C</step><octave>4</octave></pitch><duration>4</duration></note></measure>
<measure number="2"><note><pitch><step>E</step><octave>4</octave></pitch><duration>4</duration></note></measure>
</part></score-partwise>"#,
    )
    .unwrap();
    let db = dir.path().join("log.sqlite3");
    let s = score.to_str().unwrap();
    let (ok, out) = piano(&db, &["segment", "add", s, "1-2"]);
    assert!(!ok);
    assert!(out.contains("bar 1: grace note"), "{out}");
    let (ok, out) = piano(&db, &["segment", "add", s, "2"]);
    assert!(ok, "{out}");
}
