use score::{load_file, pitch_name, Hand, Hands, Segment};
use std::path::PathBuf;

fn corpus(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/scores")
        .join(name)
}

#[test]
fn five_finger_study_imports() {
    let (score, xml) = load_file(&corpus("five_finger_c.musicxml")).unwrap();
    assert!(xml.contains("score-partwise"));
    assert_eq!(score.title, "Five-finger study in C");
    assert_eq!(score.tempo_bpm, Some(100.0));
    assert_eq!(score.measures.len(), 5);
    assert_eq!(score.unfolded.len(), 5);
    assert!(score.unsupported.is_empty(), "{:?}", score.unsupported);
    assert_eq!(score.revision.len(), 64);

    let seg = Segment::resolve(&score, "all").unwrap();
    let notes = seg.expected_notes(&score);
    let rh: Vec<_> = notes.iter().filter(|n| n.hand == Hand::Right).collect();
    let lh: Vec<_> = notes.iter().filter(|n| n.hand == Hand::Left).collect();
    assert_eq!(rh.len(), 4 + 2 + 3 + 7 + 3);
    assert_eq!(lh.len(), 1 + 4 + 1 + 4 + 1);
    // Bar 2 beat 1: the left-hand chord.
    let chord: Vec<_> = lh
        .iter()
        .filter(|n| n.position.bar == "2" && n.position.beat == 1.0)
        .map(|n| pitch_name(n.pitch))
        .collect();
    assert_eq!(chord, ["C3", "E3", "G3"]);
    // Sixteenths in bar 4.
    let b4: Vec<_> = rh
        .iter()
        .filter(|n| n.position.bar == "4")
        .map(|n| n.position.beat)
        .collect();
    assert_eq!(b4, [1.0, 1.25, 1.5, 1.75, 2.0, 3.0, 4.0]);
    assert!(rh
        .iter()
        .any(|n| n.position.bar == "4" && n.position.beat == 4.0 && n.staccato));
}

#[test]
fn repeats_unfold_with_endings_and_ties_merge() {
    let (score, _) = load_file(&corpus("repeat_endings.musicxml")).unwrap();
    let order: Vec<(String, u32)> = score
        .unfolded
        .iter()
        .map(|u| (score.measures[u.measure].number.clone(), u.pass))
        .collect();
    let expect: Vec<(String, u32)> = [
        ("1", 1),
        ("2", 1),
        ("3", 1),
        ("1", 2),
        ("2", 2),
        ("4", 2),
        ("5", 1),
    ]
    .iter()
    .map(|(a, b)| (a.to_string(), *b))
    .collect();
    assert_eq!(order, expect);

    let all = Segment::resolve(&score, "all").unwrap();
    let notes = all.expected_notes(&score);
    // The tied C4 from bar 4 into bar 5 is one attack lasting 5 quarters.
    let c4: Vec<_> = notes
        .iter()
        .filter(|n| n.position.bar == "4" && n.hand == Hand::Right)
        .collect();
    assert_eq!(c4.len(), 1);
    assert_eq!(c4[0].duration, score::Q::from_integer(5));
    assert!(!notes
        .iter()
        .any(|n| n.position.bar == "5" && n.hand == Hand::Right));

    // Occurrences differ by pass.
    let bar2: Vec<_> = notes
        .iter()
        .filter(|n| n.position.bar == "2" && n.hand == Hand::Right)
        .collect();
    assert_eq!(bar2.len(), 6);
    assert_eq!(bar2[0].occurrence.note, bar2[3].occurrence.note);
    assert_ne!(bar2[0].occurrence, bar2[3].occurrence);
    assert_eq!(bar2[3].position.pass, 2);
    assert!(bar2[3].position.repeated);
}

#[test]
fn segment_specs() {
    let (score, _) = load_file(&corpus("repeat_endings.musicxml")).unwrap();
    // Bars inside a repeated section: one pass.
    let s = Segment::resolve(&score, "1-2").unwrap();
    assert_eq!((s.start, s.end), (0, 1));
    // A range that runs past the repeat sign includes the repeat.
    let s = Segment::resolve(&score, "1-5").unwrap();
    assert_eq!((s.start, s.end), (0, 6));
    // Both passes of the section, explicitly.
    let s = Segment::resolve(&score, "1-2.2").unwrap();
    assert_eq!((s.start, s.end), (0, 4));
    let s = Segment::resolve(&score, "1-2.1").unwrap();
    assert_eq!((s.start, s.end), (0, 1));
    let s = Segment::resolve(&score, "1.2-5").unwrap();
    assert_eq!((s.start, s.end), (3, 6));
    let s = Segment::resolve(&score, "u2-u3").unwrap();
    assert_eq!((s.start, s.end), (1, 2));
    assert!(Segment::resolve(&score, "9-10").is_err());
    let s = Segment::resolve(&score, "4").unwrap();
    assert_eq!((s.start, s.end), (5, 5));
}

#[test]
fn unsupported_notation_is_reported() {
    let xml = r#"<?xml version="1.0"?>
<score-partwise><part-list><score-part id="P1"/></part-list><part id="P1">
<measure number="1"><attributes><divisions>1</divisions><time><beats>2</beats><beat-type>4</beat-type></time></attributes>
<note><grace/><pitch><step>D</step><octave>4</octave></pitch><voice>1</voice></note>
<note><pitch><step>C</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice></note>
<backup><duration>1</duration></backup>
<note><pitch><step>E</step><octave>4</octave></pitch><duration>1</duration><voice>2</voice></note>
<note><pitch><step>F</step><octave>4</octave></pitch><duration>1</duration><voice>1</voice><notations><ornaments><trill-mark/></ornaments></notations></note>
</measure>
<measure number="2"><direction><direction-type><words>D.C.</words></direction-type><sound dacapo="yes"/></direction>
<note><rest/><duration>2</duration></note></measure>
</part></score-partwise>"#;
    let score = score::parse_musicxml(xml).unwrap();
    let what: Vec<_> = score.unsupported.iter().map(|u| u.what.as_str()).collect();
    assert!(what.contains(&"grace note"));
    assert!(what.contains(&"ornament"));
    assert!(what.contains(&"two voices in one hand"));
    assert!(what.contains(&"D.C./D.S./coda jump (not unfolded)"));
}

#[test]
fn time_signature_in_a_later_attributes_element() {
    let xml = r#"<?xml version="1.0"?>
<score-partwise><part-list><score-part id="P1"/></part-list><part id="P1">
<measure number="1"><attributes><divisions>1</divisions></attributes>
<attributes><time><beats>3</beats><beat-type>4</beat-type></time></attributes>
<note><pitch><step>C</step><octave>4</octave></pitch><duration>3</duration></note></measure>
<measure number="2"><note><pitch><step>D</step><octave>4</octave></pitch><duration>3</duration></note></measure>
</part></score-partwise>"#;
    let score = score::parse_musicxml(xml).unwrap();
    assert_eq!(score.measures[0].time.beats, 3);
    assert_eq!(score.measures[0].duration, score::Q::from_integer(3));
    assert_eq!(score.unfolded_start[1], score::Q::from_integer(3));
}

#[test]
fn tie_into_second_ending_links_on_its_pass() {
    // 1 (C4 tie start) | [1. 2 (C4 tie stop) :| [2. 3 (C4 tie stop)
    let note = |tie: &str| {
        format!(
            r#"<note><pitch><step>C</step><octave>4</octave></pitch><duration>4</duration><tie type="{tie}"/></note>"#
        )
    };
    let xml = format!(
        r#"<?xml version="1.0"?>
<score-partwise><part-list><score-part id="P1"/></part-list><part id="P1">
<measure number="1"><barline location="left"><repeat direction="forward"/></barline>
<attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time></attributes>{}</measure>
<measure number="2"><barline location="left"><ending number="1" type="start"/></barline>{}
<barline location="right"><ending number="1" type="stop"/><repeat direction="backward"/></barline></measure>
<measure number="3"><barline location="left"><ending number="2" type="start"/></barline>{}
<barline location="right"><ending number="2" type="discontinue"/></barline></measure>
</part></score-partwise>"#,
        note("start"),
        note("stop"),
        note("stop")
    );
    let score = score::parse_musicxml(&xml).unwrap();
    let all = Segment::resolve(&score, "all").unwrap();
    let notes = all.expected_notes(&score);
    // One attack per pass, each held for two bars.
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes
        .iter()
        .all(|n| n.position.bar == "1" && n.duration == score::Q::from_integer(8)));
    assert_eq!(notes[1].position.pass, 2);
}

#[test]
fn unison_of_two_voices_is_one_key_press() {
    // Voice 1: D5 half. Voice 2: D5 quarter, then B4 quarter.
    let xml = r#"<?xml version="1.0"?>
<score-partwise><part-list><score-part id="P1"/></part-list><part id="P1">
<measure number="1"><attributes><divisions>1</divisions><time><beats>2</beats><beat-type>4</beat-type></time></attributes>
<note><pitch><step>D</step><octave>5</octave></pitch><duration>2</duration><voice>1</voice></note>
<backup><duration>2</duration></backup>
<note><pitch><step>D</step><octave>5</octave></pitch><duration>1</duration><voice>2</voice></note>
<note><pitch><step>B</step><octave>4</octave></pitch><duration>1</duration><voice>2</voice></note>
</measure></part></score-partwise>"#;
    let score = score::parse_musicxml(xml).unwrap();
    let notes = Segment::resolve(&score, "all")
        .unwrap()
        .expected_notes(&score);
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert_eq!(
        (notes[0].pitch, notes[0].duration),
        (74, score::Q::from_integer(2))
    );
    assert_eq!(notes[1].pitch, 71);
}

#[test]
fn segment_descriptions() {
    let (score, _) = load_file(&corpus("repeat_endings.musicxml")).unwrap();
    let d = |spec: &str| Segment::resolve(&score, spec).unwrap().describe(&score);
    assert_eq!(d("1-2"), "bars 1–2, first time");
    assert_eq!(d("1.2-2.2"), "bars 1–2, second time");
    assert_eq!(d("4"), "bar 4");
    assert_eq!(d("all"), "bar 1 (first time) to bar 5, 7 bars");
    let (five, _) = load_file(&corpus("five_finger_c.musicxml")).unwrap();
    assert_eq!(
        Segment::resolve(&five, "2-4").unwrap().describe(&five),
        "bars 2–4"
    );
}

#[test]
fn one_hand_segments_expect_that_hand_only() {
    let (score, _) = load_file(&corpus("five_finger_c.musicxml")).unwrap();
    let both = Segment::resolve(&score, "all").unwrap();
    let all = both.expected_notes(&score);
    for (hands, hand) in [(Hands::Right, Hand::Right), (Hands::Left, Hand::Left)] {
        let one = Segment {
            hands,
            ..both.clone()
        };
        let notes = one.expected_notes(&score);
        assert!(!notes.is_empty());
        assert!(notes.iter().all(|n| n.hand == hand));
        assert_eq!(notes.len(), all.iter().filter(|n| n.hand == hand).count());
    }
}

#[test]
fn ties_crossing_segment_boundaries_resolve_within_segment() {
    // Bar 1: C4 whole (tie start)
    // Bar 2: C4 half (tie stop + start), C4 half (tie stop + start)
    // Bar 3: C4 half (tie stop), D4 half
    let xml = r#"<?xml version="1.0"?>
<score-partwise><part-list><score-part id="P1"/></part-list><part id="P1">
<measure number="1"><attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time></attributes>
<note><pitch><step>C</step><octave>4</octave></pitch><duration>4</duration><tie type="start"/></note></measure>
<measure number="2">
<note><pitch><step>C</step><octave>4</octave></pitch><duration>2</duration><tie type="stop"/><tie type="start"/></note>
<note><pitch><step>C</step><octave>4</octave></pitch><duration>2</duration><tie type="stop"/><tie type="start"/></note></measure>
<measure number="3">
<note><pitch><step>C</step><octave>4</octave></pitch><duration>2</duration><tie type="stop"/></note>
<note><pitch><step>D</step><octave>4</octave></pitch><duration>2</duration></note></measure>
</part></score-partwise>"#;
    let score = score::parse_musicxml(xml).unwrap();

    // Segment 2-3: tie entering bar 2 is ONE fresh attack lasting 2 + 2 + 2 = 6 quarters,
    // followed by D4 in bar 3.
    let seg23 = Segment::resolve(&score, "2-3")
        .unwrap()
        .expected_notes(&score);
    assert_eq!(seg23.len(), 2, "{seg23:?}");
    assert_eq!(seg23[0].position.bar, "2");
    assert_eq!(seg23[0].position.beat, 1.0);
    assert_eq!(seg23[0].duration, score::Q::from_integer(6));
    assert_eq!(seg23[1].position.bar, "3");
    assert_eq!(seg23[1].position.beat, 3.0);

    // Segment 1: tie leaving bar 1 stops at the end of bar 1 (4 quarters, not 10).
    let seg1 = Segment::resolve(&score, "1")
        .unwrap()
        .expected_notes(&score);
    assert_eq!(seg1.len(), 1);
    assert_eq!(seg1[0].duration, score::Q::from_integer(4));
}

#[test]
fn ties_into_different_endings_keep_each_pass_duration() {
    // Bar 1: C4 whole (tie start)
    // Ending 1 (bar 2): C4 half (tie stop), D4 half
    // Ending 2 (bar 3): C4 whole (tie stop)
    let xml = r#"<?xml version="1.0"?>
<score-partwise><part-list><score-part id="P1"/></part-list><part id="P1">
<measure number="1"><barline location="left"><repeat direction="forward"/></barline>
<attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time></attributes>
<note><pitch><step>C</step><octave>4</octave></pitch><duration>4</duration><tie type="start"/></note></measure>
<measure number="2"><barline location="left"><ending number="1" type="start"/></barline>
<note><pitch><step>C</step><octave>4</octave></pitch><duration>2</duration><tie type="stop"/></note>
<note><pitch><step>D</step><octave>4</octave></pitch><duration>2</duration></note>
<barline location="right"><ending number="1" type="stop"/><repeat direction="backward"/></barline></measure>
<measure number="3"><barline location="left"><ending number="2" type="start"/></barline>
<note><pitch><step>C</step><octave>4</octave></pitch><duration>4</duration><tie type="stop"/></note>
<barline location="right"><ending number="2" type="discontinue"/></barline></measure>
</part></score-partwise>"#;
    let score = score::parse_musicxml(xml).unwrap();
    let notes = Segment::resolve(&score, "all")
        .unwrap()
        .expected_notes(&score);
    let c4s: Vec<_> = notes.iter().filter(|n| n.pitch == 60).collect();
    assert_eq!(c4s.len(), 2, "{notes:?}");
    assert_eq!(c4s[0].position.pass, 1);
    assert_eq!(c4s[0].duration, score::Q::from_integer(6));
    assert_eq!(c4s[1].position.pass, 2);
    assert_eq!(c4s[1].duration, score::Q::from_integer(8));
}
