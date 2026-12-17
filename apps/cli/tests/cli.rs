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

#[test]
fn segment_add_updates_settings_and_rejects_empty_bars_and_bad_tempos() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("log.sqlite3");
    let score = "corpus/scores/five_finger_c.musicxml";
    let (ok, out) = piano(&db, &["segment", "add", score, "1-2", "--tempo", "80"]);
    assert!(ok, "{out}");
    // Same bars, same settings: fine.
    let (ok, out) = piano(&db, &["segment", "add", score, "1-2"]);
    assert!(ok, "{out}");
    // Same bars, another tempo: the same segment, at the new tempo.
    let (ok, out) = piano(&db, &["segment", "add", score, "1-2", "--tempo", "92"]);
    assert!(ok, "{out}");
    assert!(
        out.contains("Already defined: segment 1") && out.contains("target 92 bpm"),
        "{out}"
    );

    let (ok, out) = piano(&db, &["segment", "add", score, "3-4", "--tempo", "0"]);
    assert!(!ok);
    assert!(out.contains("tempo must be a positive number"), "{out}");
    let (ok, out) = piano(
        &db,
        &["grade", "1", "corpus/takes/clean.json", "--tempo", "-5"],
    );
    assert!(!ok, "{out}");
    let (ok, out) = piano(&db, &["takes"]);
    assert!(ok && out.contains("No takes yet"), "{out}");
}

#[test]
fn segments_can_be_renamed_retimed_and_archived() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("log.sqlite3");
    let score = "corpus/scores/five_finger_c.musicxml";
    let (ok, out) = piano(&db, &["segment", "add", score, "1-2", "--tempo", "80"]);
    assert!(ok, "{out}");
    let (ok, out) = piano(&db, &["grade", "1", "corpus/takes/clean.json"]);
    assert!(ok, "{out}");

    let (ok, out) = piano(&db, &["segment", "rename", "1", "Opening"]);
    assert!(ok && out.contains("is now \"Opening\""), "{out}");
    let (ok, out) = piano(&db, &["segment", "tempo", "1", "100"]);
    assert!(ok && out.contains("target of 100 bpm (was 80)"), "{out}");
    let (ok, list) = piano(&db, &["segment", "list"]);
    assert!(ok, "{list}");
    // The variants follow: `Opening, right hand at 60%` at 60 bpm.
    assert!(
        list.lines()
            .any(|l| l.contains("Opening, right hand at 60%") && l.contains(" 60 bpm")),
        "{list}"
    );
    // A variant's name is its segment's.
    let variant = list
        .lines()
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap();
    let (ok, out) = piano(&db, &["segment", "rename", variant, "Mine"]);
    assert!(!ok && out.contains("follow that segment's"), "{out}");

    let (ok, out) = piano(&db, &["segment", "archive", "1"]);
    assert!(ok && out.contains("archived, with its 8 variants"), "{out}");
    let (ok, list) = piano(&db, &["segment", "list"]);
    assert!(
        ok && list.contains("No segments yet") && list.contains("9 archived"),
        "{list}"
    );
    let (ok, list) = piano(&db, &["segment", "list", "--all"]);
    assert!(
        ok && list.contains("Opening")
            && list.contains("(archived)")
            && !list.contains("No segments yet"),
        "{list}"
    );
    // A variant cannot come back on its own.
    let (ok, out) = piano(&db, &["segment", "restore", variant]);
    assert!(!ok && out.contains("restore that segment first"), "{out}");
    // The take is still there, and replays as it was.
    let (ok, out) = piano(&db, &["replay", "1"]);
    assert!(ok && out.contains("identical"), "{out}");
    // Defining the bars again brings the segment back.
    let (ok, out) = piano(&db, &["segment", "add", score, "1-2"]);
    assert!(
        ok && out.contains("Already defined: segment 1: \"Opening\""),
        "{out}"
    );
    let (ok, list) = piano(&db, &["segment", "list"]);
    assert!(ok && !list.contains("archived"), "{list}");
}

#[test]
fn segment_with_only_rests_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let score = dir.path().join("rest.musicxml");
    std::fs::write(
        &score,
        r#"<?xml version="1.0"?><score-partwise><part-list><score-part id="P1"/></part-list><part id="P1">
<measure number="1"><attributes><divisions>1</divisions></attributes><note><rest/><duration>4</duration></note></measure>
<measure number="2"><note><pitch><step>C</step><octave>4</octave></pitch><duration>4</duration></note></measure>
</part></score-partwise>"#,
    )
    .unwrap();
    let take = dir.path().join("take.json");
    std::fs::write(
        &take,
        r#"{"format":"piano-take/1","notes":[{"t_ms":0,"pitch":"C4","dur_ms":400}]}"#,
    )
    .unwrap();
    let db = dir.path().join("log.sqlite3");
    let (s, t) = (score.to_str().unwrap(), take.to_str().unwrap());
    let (ok, out) = piano(&db, &["segment", "add", s, "1"]);
    assert!(!ok);
    assert!(out.contains("contain no notes"), "{out}");
    // Evaluating directly does not panic either.
    let (ok, out) = piano(&db, &["check", s, "1", t]);
    assert!(ok, "{out}");
    assert!(
        out.contains("Ungraded: the segment has no notes to play"),
        "{out}"
    );
}

#[test]
fn revision_prefixes_are_not_patterns() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("log.sqlite3");
    let (ok, out) = piano(&db, &["import", "corpus/scores/five_finger_c.musicxml"]);
    assert!(ok, "{out}");
    for pattern in ["_", "%", "%%"] {
        let (ok, out) = piano(&db, &["bars", pattern]);
        assert!(!ok, "{pattern} matched: {out}");
        assert!(
            out.contains("neither a file nor a stored score revision"),
            "{out}"
        );
    }
    let rev = out
        .lines()
        .find_map(|l| l.trim().strip_prefix("revision "))
        .unwrap()
        .to_string();
    let (ok, out) = piano(&db, &["bars", &rev[..8]]);
    assert!(ok, "{out}");
    let (ok, _) = piano(&db, &["bars", &rev[..8].to_uppercase()]);
    assert!(!ok, "revision prefixes are case-sensitive");
}

#[test]
fn record_without_a_terminal_needs_another_way_to_stop() {
    // Test processes get a closed stdin, like a script or launcher would.
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("log.sqlite3");
    let (ok, out) = piano(
        &db,
        &[
            "segment",
            "add",
            "corpus/scores/five_finger_c.musicxml",
            "1-2",
        ],
    );
    assert!(ok, "{out}");
    let (ok, out) = piano(&db, &["record", "1", "--silence", "0"]);
    assert!(!ok);
    if cfg!(feature = "live") {
        assert!(out.contains("stdin is not a terminal"), "{out}");
    } else {
        assert!(out.contains("no live MIDI support"), "{out}");
    }
}

#[test]
fn keyboard_record_needs_a_terminal() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("log.sqlite3");
    let (ok, out) = piano(
        &db,
        &[
            "segment",
            "add",
            "corpus/scores/five_finger_c.musicxml",
            "1-2",
        ],
    );
    assert!(ok, "{out}");
    let (ok, out) = piano(&db, &["record", "1", "--keyboard", "--layout", "qwerty"]);
    assert!(!ok);
    assert!(
        out.contains("--keyboard reads the keys from a terminal"),
        "{out}"
    );
    let (ok, out) = piano(&db, &["record", "1", "--keyboard", "--port", "0"]);
    assert!(!ok);
    assert!(out.contains("cannot be used with"), "{out}");
}

fn piano_with_input(db: &Path, args: &[&str], input: &str) -> (bool, String) {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = Command::new(env!("CARGO_BIN_EXE_piano"))
        .arg("--db")
        .arg(db)
        .args(args)
        .current_dir(repo())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run piano");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), text)
}

#[test]
fn labelled_takes_validate_and_the_final_check_opens_held_out_takes_once() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("log.sqlite3");
    let (ok, out) = piano(
        &db,
        &[
            "segment",
            "add",
            "corpus/scores/five_finger_c.musicxml",
            "all",
        ],
    );
    assert!(ok, "{out}");
    // (take, what the player answers: grade, then slips, then an empty line)
    let takes = [
        ("clean", "g\n\n"),
        ("wrong_note", "h\n3:2 wrong\n\n"),
        ("missed_note", "h\n1:3 missed\n\n"),
        ("hesitation", "h\n2:3 hes\n\n"), // held out
        ("extra_note", "h\n2 extra\n\n"),
        ("slower", "h\n\n"),
        ("stop", "a\n4 stop\n\n"),
        ("clean_fast", "e\n\n"), // held out
        ("spread_chord", "g\n\n"),
        ("many_errors", "a\n1 pitch\n3:3 m\n4 x\n\n"),
        ("restart", "a\n1 restart\n\n"),
        ("stop_midway", "a\n3:2 stop\n\n"), // held out
    ];
    for (i, (take, answers)) in takes.iter().enumerate() {
        let file = format!("corpus/takes/{take}.json");
        let (ok, out) = piano_with_input(&db, &["grade", "1", &file, "--label"], answers);
        assert!(ok, "{out}");
        assert!(out.contains("Before you see the report"), "{out}");
        if i == 2 {
            // Too few held-out takes for the final check yet.
            let (ok, out) = piano(&db, &["validate", "--final", "--sweep-seeds", "0"]);
            assert!(!ok);
            assert!(out.contains("needs at least 3 held-out takes"), "{out}");
        }
    }

    let (ok, out) = piano(&db, &["validate", "--sweep-seeds", "0"]);
    assert!(ok, "{out}");
    assert!(
        out.contains("Controlled corpus   33 of 33 cases pass  ok"),
        "{out}"
    );
    assert!(
        out.contains("12 stored takes reproduce exactly  ok"),
        "{out}"
    );
    assert!(
        out.contains("9 judged, need 8; 3 held out, not opened"),
        "{out}"
    );
    assert!(out.contains("9 of 9 agree"), "{out}");
    assert!(!out.contains("NOT MET"), "{out}");
    assert!(out.contains("run `piano validate --final` once"), "{out}");

    let (ok, out) = piano(&db, &["validate", "--final", "--sweep-seeds", "0"]);
    assert!(ok, "{out}");
    assert!(out.contains("held-out takes (3)"), "{out}");
    assert!(out.contains("milestone 1 passes"), "{out}");
    assert!(!out.contains("no longer blind"), "{out}");
    let (_, out) = piano(&db, &["validate", "--final", "--sweep-seeds", "0"]);
    assert!(out.contains("no longer blind"), "{out}");
}

/// Save a review of a take as the desktop app does: the findings shown, less
/// those at `disputed`, plus `missed`.
fn review(db: &Path, take_id: i64, rating: Option<&str>, disputed: &[usize], missed: &[&str]) {
    let st = store::Store::open(db).unwrap();
    let evals = st.evaluations(take_id).unwrap();
    let latest = evals.last().unwrap();
    let e = practice::pipeline::from_record(&latest.record).unwrap();
    let missed: Vec<_> = missed
        .iter()
        .map(|m| practice::labels::parse_player_event(m).unwrap())
        .collect();
    let (events, not) = practice::labels::review_events(&e.findings, disputed, &missed).unwrap();
    st.insert_review(&store::ReviewRow {
        take_id,
        evaluation_id: latest.id,
        created_at: "now".into(),
        rating: rating
            .map(String::from)
            .unwrap_or_else(|| latest.record.rating.clone().unwrap()),
        events: serde_json::to_string(&events).unwrap(),
        disputed: serde_json::to_string(&not).unwrap(),
        missed: serde_json::to_string(&missed).unwrap(),
        held_out: false,
    })
    .unwrap();
}

#[test]
fn reviewed_takes_validate_with_their_corrections() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("log.sqlite3");
    let (ok, out) = piano(
        &db,
        &[
            "segment",
            "add",
            "corpus/scores/five_finger_c.musicxml",
            "all",
        ],
    );
    assert!(ok, "{out}");
    for take in ["clean", "wrong_note", "hesitation", "slower"] {
        let (ok, out) = piano(&db, &["grade", "1", &format!("corpus/takes/{take}.json")]);
        assert!(ok, "{out}");
    }
    // Left alone: agrees.
    review(&db, 1, None, &[], &[]);
    // The wrong note was not a mistake.
    review(&db, 2, None, &[], &[]);
    review(&db, 2, None, &[0], &[]);
    // A stop the evaluator did not find, and another grade.
    review(&db, 3, Some("again"), &[], &["4 stop"]);
    // Take 4 is not reviewed: it does not count.
    let (ok, out) = piano(
        &db,
        &[
            "validate",
            "--corpus",
            "does-not-exist",
            "--sweep-seeds",
            "0",
        ],
    );
    assert!(ok, "{out}");
    assert!(out.contains("3 judged, need 8"), "{out}");
    assert!(out.contains("2 of 3 agree"), "{out}");
    assert!(out.contains("you said again, the evaluator hard"), "{out}");
    assert!(
        out.contains("found wrong note at bar 3 beat 2, which you marked as not a mistake"),
        "{out}"
    );
    assert!(out.contains("your slip stop at bar 4, not found"), "{out}");
    assert!(
        out.contains("record more takes in the desktop app"),
        "{out}"
    );
}

#[test]
fn disagreements_are_listed() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("log.sqlite3");
    piano(
        &db,
        &[
            "segment",
            "add",
            "corpus/scores/five_finger_c.musicxml",
            "all",
        ],
    );
    // The player hears a hesitation the evaluator does not find, and grades
    // a take Good that the evaluator rates Hard.
    let (ok, out) = piano_with_input(
        &db,
        &["grade", "1", "corpus/takes/clean.json", "--label"],
        "g\n4 hes\n\n",
    );
    assert!(ok, "{out}");
    let (ok, out) = piano_with_input(
        &db,
        &["grade", "1", "corpus/takes/wrong_note.json", "--label"],
        "good\nnonsense\n\n",
    );
    assert!(ok, "{out}");
    assert!(
        out.contains("unknown event") || out.contains("write the bar"),
        "{out}"
    );
    let (ok, out) = piano(
        &db,
        &[
            "validate",
            "--corpus",
            "does-not-exist",
            "--sweep-seeds",
            "0",
        ],
    );
    assert!(ok, "{out}");
    assert!(out.contains("Controlled corpus   skipped"), "{out}");
    assert!(out.contains("1 of 2 agree"), "{out}");
    assert!(
        out.contains("your slip hesitation at bar 4, not found"),
        "{out}"
    );
    assert!(out.contains("you said good, the evaluator hard"), "{out}");
    assert!(
        out.contains("found wrong note at bar 3 beat 2, which is not one of your slips"),
        "{out}"
    );
}

#[test]
fn the_sweep_measures_one_piece_and_names_how_to_reproduce_a_take() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("unused.sqlite3");
    let (ok, out) = piano(
        &db,
        &[
            "sweep",
            "--piece",
            "twinkle-twinkle",
            "--seeds",
            "3",
            "--json",
        ],
    );
    let v = json(&out);
    let stats = v["stats"].as_array().unwrap();
    assert_eq!(stats.len(), 2, "both profiles: {out}");
    for s in stats {
        assert!(s["takes"].as_u64().unwrap() > 10, "{s}");
        assert!(s["injected"].as_u64().unwrap() > 0, "{s}");
        assert_eq!(s["rules_broken"], 0, "{s}");
    }
    assert_eq!(ok, v["passed"].as_bool().unwrap());
    // The same seeds give the same takes.
    let (_, again) = piano(
        &db,
        &[
            "sweep",
            "--piece",
            "twinkle-twinkle",
            "--seeds",
            "3",
            "--json",
        ],
    );
    assert_eq!(out, again);
    let (ok, out) = piano(&db, &["sweep", "--profile", "sloppy", "--seeds", "1"]);
    assert!(!ok && out.contains("unknown profile"), "{out}");
    // A sweep that grades nothing does not pass.
    let (ok, out) = piano(
        &db,
        &["sweep", "--piece", "twinkle-twinkle", "--seeds", "0"],
    );
    assert!(!ok && out.contains("no take was graded"), "{out}");
}

#[test]
fn the_sweep_grades_with_candidate_thresholds() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("unused.sqlite3");
    // Thresholds under which no pause is long enough to be a hesitation.
    let th = dir.path().join("th.json");
    std::fs::write(&th, r#"{"hesitation_min_ratio": 100.0}"#).unwrap();
    let hesitations = |extra: &[&str]| {
        let mut args = vec![
            "sweep",
            "--piece",
            "twinkle-twinkle",
            "--profile",
            "steady",
            "--seeds",
            "6",
            "--json",
        ];
        args.extend_from_slice(extra);
        let (_, out) = piano(&db, &args);
        let by_kind = json(&out)["stats"][0]["by_kind"]["hesitation"].clone();
        (by_kind[0].as_u64().unwrap(), by_kind[1].as_u64().unwrap())
    };
    let (n, found) = hesitations(&[]);
    assert!(n > 0 && found == n, "{found} of {n} hesitations found");
    let (n, found) = hesitations(&["--thresholds", th.to_str().unwrap()]);
    assert!(n > 0 && found == 0, "{found} of {n} hesitations found");
}

#[test]
fn validate_runs_the_sweep_and_checks_the_grade_rules() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("log.sqlite3");
    let (ok, out) = piano(
        &db,
        &[
            "segment",
            "add",
            "corpus/scores/five_finger_c.musicxml",
            "all",
        ],
    );
    assert!(ok, "{out}");
    for take in ["clean", "wrong_note", "stop", "disconnect_five"] {
        let (ok, out) = piano(&db, &["grade", "1", &format!("corpus/takes/{take}.json")]);
        assert!(ok, "{out}");
    }
    let (ok, out) = piano(
        &db,
        &[
            "validate",
            "--corpus",
            "does-not-exist",
            "--sweep-seeds",
            "0",
        ],
    );
    assert!(ok, "{out}");
    assert!(out.contains("Synthetic sweep     skipped"), "{out}");
    assert!(
        out.contains("4 of 4 stored grades follow them  ok"),
        "{out}"
    );
}

#[test]
fn every_repertoire_segment_grades_a_clean_take_as_good() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("log.sqlite3");
    let (ok, out) = piano(&db, &["repertoire", "add", "--all"]);
    assert!(ok, "{out}");
    let library: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(repo().join("repertoire/library.json")).unwrap(),
    )
    .unwrap();
    let mut id = 0;
    for piece in library["pieces"].as_array().unwrap() {
        let score = format!(
            "repertoire/scores/{}.musicxml",
            piece["id"].as_str().unwrap()
        );
        let tempo = piece["tempo"].to_string();
        for seg in piece["segments"].as_array().unwrap() {
            id += 1;
            let bars = seg["bars"].as_str().unwrap();
            let take = dir.path().join(format!("{id}.json"));
            let take = take.to_str().unwrap();
            let (ok, out) = piano(
                &db,
                &[
                    "synth",
                    &score,
                    bars,
                    "--tempo",
                    &tempo,
                    "--jitter-ms",
                    "6",
                    "--seed",
                    &id.to_string(),
                    "-o",
                    take,
                ],
            );
            assert!(ok, "{out}");
            let (ok, out) = piano(&db, &["grade", &id.to_string(), take, "--json"]);
            assert!(ok, "{out}");
            let v: serde_json::Value = serde_json::from_str(&out).unwrap();
            let r = &v["result"];
            assert_eq!(
                r["outcome"]["rating"], "good",
                "{score} {bars}: {}",
                r["outcome"]
            );
            assert_eq!(
                r["findings"].as_array().unwrap().len(),
                0,
                "{score} {bars}: {}",
                r["findings"]
            );
        }
    }
    assert_eq!(id, 274);
    let (ok, out) = piano(&db, &["repertoire", "add", "schumann-op68-18"]);
    assert!(
        ok && out.contains("segment  176  1-4"),
        "adding again reuses the segments: {out}"
    );
}

#[test]
fn one_hand_variants_expect_that_hand_alone() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("log.sqlite3");
    let (ok, out) = piano(&db, &["repertoire", "add", "schumann-op68-18"]);
    assert!(ok, "{out}");
    let (ok, list) = piano(&db, &["segment", "list"]);
    assert!(ok, "{list}");
    // `  id  name  bars 5-8  right   60%  ...`
    let row = list
        .lines()
        .find(|l| l.contains("bars 5-8") && l.contains("right") && l.contains(" 60%"))
        .unwrap_or_else(|| panic!("no right-hand 60% variant of bars 5-8: {list}"));
    let words: Vec<&str> = row.split_whitespace().collect();
    let id = words[0];
    let bpm = words[words.iter().position(|w| *w == "bpm").unwrap() - 1];
    let score = "repertoire/scores/schumann-op68-18.musicxml";
    let take = |hands: &str| {
        let path = dir.path().join(format!("{hands}.json"));
        let (ok, out) = piano(
            &db,
            &[
                "synth",
                score,
                "5-8",
                "--tempo",
                bpm,
                "--hands",
                hands,
                "-o",
                path.to_str().unwrap(),
            ],
        );
        assert!(ok, "{out}");
        path
    };
    let grade = |path: &Path| {
        let (ok, out) = piano(&db, &["grade", id, path.to_str().unwrap(), "--json"]);
        assert!(ok, "{out}");
        json(&out)["result"].clone()
    };
    let r = grade(&take("right"));
    assert_eq!(r["outcome"]["rating"], "good", "{}", r["outcome"]);
    assert_eq!(
        r["findings"].as_array().unwrap().len(),
        0,
        "{}",
        r["findings"]
    );
    assert_eq!(r["metrics"]["target_bpm"].as_f64(), bpm.parse().ok());
    // Both hands on a right-hand variant: the left hand's notes are extra.
    let r = grade(&take("both"));
    let findings = r["findings"].as_array().unwrap();
    assert!(!findings.is_empty());
    assert!(
        findings.iter().all(|f| f["kind"] == "extra_note"),
        "{findings:?}"
    );
}

#[test]
fn repertoire_list_filters_sorts_and_adds_what_it_shows() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("log.sqlite3");
    let (ok, out) = piano(&db, &["repertoire", "list", "--tag", "Canon"]);
    assert!(
        ok && out.contains("frere-jacques") && out.contains("1 of "),
        "{out}"
    );
    let (ok, out) = piano(
        &db,
        &[
            "repertoire",
            "list",
            "--level",
            "2",
            "--search",
            "BARTOK",
            "--sort",
            "tempo",
        ],
    );
    assert!(ok, "{out}");
    let ids: Vec<_> = out
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .filter(|w| w.starts_with("bartok-"))
        .collect();
    // 72, 76, then the two at 112 in library order.
    assert_eq!(
        ids,
        [
            "bartok-for-children-3",
            "bartok-for-children-2",
            "bartok-for-children-1",
            "bartok-for-children-6"
        ]
    );
    let (ok, out) = piano(&db, &["repertoire", "list", "--tag", "folksong"]);
    assert!(!ok && out.contains("no tag"), "{out}");
    let (ok, out) = piano(&db, &["repertoire", "add", "--level", "1"]);
    assert!(!ok && out.contains("--all"), "{out}");
    let (ok, out) = piano(&db, &["repertoire", "add", "--all", "--tag", "canon"]);
    assert!(ok && out.contains("Frère Jacques"), "{out}");
    let (ok, out) = piano(&db, &["repertoire", "list", "--added"]);
    assert!(
        ok && out.contains("frere-jacques") && out.contains("1 of "),
        "{out}"
    );
    let (ok, out) = piano(&db, &["repertoire", "tags"]);
    assert!(
        ok && out.contains("left-hand-melody") && out.contains("read from the score"),
        "{out}"
    );
}

#[test]
fn repertoire_show_previews_a_piece_without_adding_it() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("log.sqlite3");
    let (ok, out) = piano(&db, &["repertoire", "show", "bartok-for-children-4"]);
    assert!(ok, "{out}");
    assert!(out.contains("51 bars · 2/4"), "{out}");
    assert!(out.contains("Segments it would define:"), "{out}");
    assert!(out.contains("bars 47–51"), "{out}");
    // Nothing was added.
    let (ok, out) = piano(&db, &["segment", "list"]);
    assert!(ok && !out.contains("Elvesztettem"), "{out}");

    let xml = dir.path().join("no4.musicxml");
    let (ok, out) = piano(
        &db,
        &[
            "repertoire",
            "show",
            "bartok-for-children-4",
            "--musicxml",
            xml.to_str().unwrap(),
        ],
    );
    assert!(ok, "{out}");
    assert!(std::fs::read_to_string(&xml)
        .unwrap()
        .contains("<score-partwise"));

    let (ok, out) = piano(&db, &["repertoire", "show", "no-such-piece"]);
    assert!(!ok && out.contains("repertoire list"), "{out}");
}

/// `piano` with its profiles in `data` and the given environment, and no
/// `--db`.
fn piano_profiles(data: &Path, env: &[(&str, &str)], args: &[&str]) -> (bool, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_piano"));
    cmd.env("PIANO_DATA_DIR", data)
        .env_remove("PIANO_DB")
        .env_remove("PIANO_PROFILE")
        .envs(env.iter().copied())
        .args(args)
        .current_dir(repo());
    let out = cmd.output().expect("run piano");
    let text =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), text)
}

#[test]
fn profiles_keep_their_own_segments() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    let run = |env: &[(&str, &str)], args: &[&str]| {
        let (ok, out) = piano_profiles(data, env, args);
        assert!(ok, "{args:?}: {out}");
        out
    };
    let list = run(&[], &["profile", "list"]);
    assert!(list.starts_with("* Default"), "{list}");
    run(&[], &["profile", "add", "Anna Lee"]);
    let (ok, out) = piano_profiles(data, &[], &["profile", "add", "anna lee"]);
    assert!(!ok && out.contains("already a profile"), "{out}");

    run(
        &[],
        &[
            "--profile",
            "anna lee",
            "repertoire",
            "add",
            "twinkle-twinkle",
        ],
    );
    assert!(run(&[], &["--profile", "Anna Lee", "segment", "list"]).contains("Twinkle"));
    assert!(run(&[("PIANO_PROFILE", "anna-lee")], &["segment", "list"]).contains("Twinkle"));
    assert!(run(&[], &["segment", "list"]).contains("No segments yet"));

    // --profile wins over PIANO_DB, and PIANO_DB over PIANO_PROFILE; an
    // empty PIANO_DB counts as unset.
    let other = data.join("elsewhere.sqlite3");
    let other = other.to_str().unwrap();
    assert!(run(
        &[("PIANO_DB", other)],
        &["--profile", "Anna Lee", "segment", "list"]
    )
    .contains("Twinkle"));
    assert!(run(
        &[("PIANO_DB", other), ("PIANO_PROFILE", "Anna Lee")],
        &["segment", "list"]
    )
    .contains("No segments yet"));
    assert!(run(
        &[("PIANO_DB", ""), ("PIANO_PROFILE", "Anna Lee")],
        &["segment", "list"]
    )
    .contains("Twinkle"));
    let (ok, out) = piano_profiles(data, &[], &["--profile", "Bob", "segment", "list"]);
    assert!(!ok && out.contains("there are: Default, Anna Lee"), "{out}");

    run(&[], &["profile", "rename", "Default", "Tim"]);
    let list = run(&[], &["--profile", "anna lee", "profile", "list"]);
    let lines: Vec<_> = list.lines().collect();
    assert!(
        lines[0].starts_with("  Tim") && lines[1].starts_with("* Anna Lee"),
        "{list}"
    );
    // A log named directly is marked even inside the data directory.
    let backup = data.join("backup.sqlite3");
    let list = run(&[], &["--db", backup.to_str().unwrap(), "profile", "list"]);
    assert!(
        list.contains("* ") && list.contains("backup.sqlite3 (from --db"),
        "{list}"
    );
}

#[test]
fn auto_schedule_status_plan_and_piece_status() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("log.sqlite3");
    let (ok, out) = piano(&db, &["repertoire", "add", "hot-cross-buns"]);
    assert!(ok, "{out}");

    // A new piece is paused: Auto schedule has nothing to practise.
    let (ok, out) = piano(&db, &["status"]);
    assert!(ok, "{out}");
    assert!(out.contains("Every piece is paused"), "{out}");
    assert!(!out.contains("streak") && !out.contains("overdue"), "{out}");
    let (ok, out) = piano(&db, &["plan"]);
    assert!(ok, "{out}");
    assert!(out.contains("nothing to play"), "{out}");
    assert!(out.contains("every piece is paused"), "{out}");

    let (ok, out) = piano(&db, &["piece", "status", "hot-cross-buns", "active"]);
    assert!(ok, "{out}");
    assert!(
        out.contains("Hot Cross Buns is now active (was paused)"),
        "{out}"
    );
    let (ok, out) = piano(&db, &["piece", "status", "hot-cross-buns"]);
    assert!(ok && out.contains("Hot Cross Buns: active"), "{out}");
    let (ok, out) = piano(&db, &["piece", "status", "hot-cross-buns", "sleeping"]);
    assert!(
        !ok && out.contains("active, maintaining or paused"),
        "{out}"
    );
    let (ok, out) = piano(&db, &["piece", "status", "ode-to-joy", "active"]);
    assert!(!ok && out.contains("add it first"), "{out}");

    let (ok, out) = piano(&db, &["status"]);
    assert!(ok, "{out}");
    assert!(
        out.contains("Repertoire health: 0 learning · 0 solid · 0 needs refresh · 3 not started"),
        "{out}"
    );
    assert!(out.contains("Active (new segments and reviews)"), "{out}");
    assert!(
        out.contains("bars 1-4") && out.contains("waits for its first cold pass"),
        "{out}"
    );
    assert!(
        out.contains("whole piece") && out.contains("unlocks once its segments graduate"),
        "{out}"
    );
    let (ok, out) = piano(&db, &["status", "--json"]);
    assert!(ok, "{out}");
    let s = json(&out);
    assert_eq!(s["health"]["not_started"], 3);
    assert_eq!(s["pieces"][0]["status"], "active");
    assert_eq!(s["items"].as_array().unwrap().len(), 3);
    assert_eq!(s["items"][0]["regime"], "unseen");

    // The plan starts with the first segment's cold probe, says why, and
    // ends.
    let (ok, out) = piano(&db, &["plan", "--minutes", "10"]);
    assert!(ok, "{out}");
    assert!(out.contains("A 10-minute session would play"), "{out}");
    assert!(out.contains("0:00  Hot Cross Buns, bars 1-4"), "{out}");
    assert!(out.contains("New segment · cold probe"), "{out}");
    assert!(out.contains("A preview, not a commitment"), "{out}");
    let (ok, out) = piano(&db, &["plan", "--minutes", "20", "--json"]);
    assert!(ok, "{out}");
    let p = json(&out);
    assert_eq!(p["steps"][0]["kind"], "probe");
    assert!(p["end"].is_string());
    for bad in ["0", "0.5", "241"] {
        let (ok, out) = piano(&db, &["plan", "--minutes", bad]);
        assert!(!ok && out.contains("between 1 and 240"), "{out}");
    }
    // Nothing was played.
    let (ok, out) = piano(&db, &["takes"]);
    assert!(ok, "{out}");
    assert!(out.contains("No takes yet"), "{out}");
}
