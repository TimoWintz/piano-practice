use midi_io::pitch_name;
use score::{load_file, Hand, Hands, Segment};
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

/// A one-part score of `measures`, each `(attributes and notes)`.
fn one_part(measures: &[&str]) -> String {
    let body: String = measures
        .iter()
        .enumerate()
        .map(|(i, m)| format!(r#"<measure number="{}">{m}</measure>"#, i + 1))
        .collect();
    format!(
        r#"<?xml version="1.0"?><score-partwise><part-list><score-part id="P1"/></part-list><part id="P1">{body}</part></score-partwise>"#
    )
}

fn pitched(step: &str, octave: u8, dur: u32, extra: &str) -> String {
    format!(
        r#"<note><pitch><step>{step}</step><octave>{octave}</octave></pitch><duration>{dur}</duration>{extra}</note>"#
    )
}

#[test]
fn note_ids_count_every_note_element_and_version_1_is_still_readable() {
    // C4, a grace D4 the reader skips, E4: version 2 numbers the grace note
    // too, so reading grace notes later will not renumber E4.
    let xml = one_part(&[&format!(
        r#"<attributes><divisions>1</divisions><time><beats>2</beats><beat-type>4</beat-type></time></attributes>{}<note><grace/><pitch><step>D</step><octave>4</octave></pitch><voice>1</voice></note>{}"#,
        pitched("C", 4, 1, ""),
        pitched("E", 4, 1, "")
    )]);
    let ids = |s: &score::Score| s.notes.iter().map(|n| n.id.0).collect::<Vec<_>>();
    let v2 = score::parse_musicxml(&xml).unwrap();
    assert_eq!(v2.parser_version, score::PARSER_VERSION);
    assert_eq!(ids(&v2), [0, 2]);
    assert_eq!(v2.note(score::NoteId(2)).pitch, Some(64));
    assert!(v2.find_note(score::NoteId(1)).is_none());
    let v1 = score::parse_musicxml_as(&xml, 1).unwrap();
    assert_eq!(ids(&v1), [0, 1]);
    assert_eq!(v1.note(score::NoteId(1)).pitch, Some(64));
    // Either way, each note knows its element, which is how the window
    // finds it on the page.
    let elements = |s: &score::Score| s.notes.iter().map(|n| n.element).collect::<Vec<_>>();
    assert_eq!(elements(&v1), [0, 2]);
    assert_eq!(elements(&v2), [0, 2]);
    assert_eq!(v1.revision, v2.revision);
    assert!(score::parse_musicxml_as(&xml, score::PARSER_VERSION + 1).is_err());
    assert!(score::parse_musicxml_as(&xml, 0).is_err());
}

#[test]
fn a_tie_across_a_repeat_continues_on_the_second_pass_only() {
    // |: C4 whole (tie stop) | C4 whole (tie start) :|
    // On the first pass bar 1's C4 is struck; on the second it continues
    // bar 2's.
    let xml = format!(
        r#"<?xml version="1.0"?><score-partwise><part-list><score-part id="P1"/></part-list><part id="P1">
<measure number="1"><attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time></attributes>{}</measure>
<measure number="2">{}<barline location="right"><repeat direction="backward"/></barline></measure>
</part></score-partwise>"#,
        pitched("C", 4, 4, r#"<tie type="stop"/>"#),
        pitched("C", 4, 4, r#"<tie type="start"/>"#)
    );
    let score = score::parse_musicxml(&xml).unwrap();
    let first = score.notes[0].id;
    let second = score.notes[1].id;
    let occ = |note, pass| score::OccurrenceId { note, pass };
    assert_eq!(score.tied_from(occ(first, 1)), None);
    assert_eq!(score.tied_from(occ(first, 2)), Some(occ(second, 1)));
    // Struck on one pass, so drawn as a note to play.
    assert!(!score.continues_tie(first));
    let notes = Segment::resolve(&score, "all")
        .unwrap()
        .expected_notes(&score);
    let at: Vec<_> = notes
        .iter()
        .map(|n| (n.position.bar.as_str(), n.position.pass, n.duration))
        .collect();
    let q = score::Q::from_integer;
    assert_eq!(at, [("1", 1, q(4)), ("2", 1, q(8)), ("2", 2, q(4))]);
    // From the second pass alone, the tie comes from outside: struck.
    let second_pass = Segment::resolve(&score, "1.2-2.2").unwrap();
    assert_eq!(second_pass.expected_notes(&score).len(), 2);
}

#[test]
fn ties_follow_their_voice_and_cross_staves() {
    // Staff 1, voice 1: C5 half tied to C5 half. Voice 2 strikes C5 on beat 2
    // and ties it to a C5 on beat 3 as well. Bar 2's E4 in staff 1 (voice 1)
    // is tied to bar 3's E4, written in staff 2 (voice 5).
    let xml = format!(
        r#"<?xml version="1.0"?><score-partwise><part-list><score-part id="P1"/></part-list><part id="P1">
<measure number="1"><attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time><staves>2</staves></attributes>
{}{}<backup><duration>4</duration></backup><forward><duration>1</duration></forward>{}{}</measure>
<measure number="2">{}</measure><measure number="3">{}</measure>
</part></score-partwise>"#,
        pitched(
            "C",
            5,
            2,
            r#"<tie type="start"/><voice>1</voice><staff>1</staff>"#
        ),
        pitched(
            "C",
            5,
            2,
            r#"<tie type="stop"/><voice>1</voice><staff>1</staff>"#
        ),
        pitched(
            "C",
            5,
            1,
            r#"<tie type="start"/><voice>2</voice><staff>1</staff>"#
        ),
        pitched(
            "C",
            5,
            1,
            r#"<tie type="stop"/><voice>2</voice><staff>1</staff>"#
        ),
        pitched(
            "E",
            4,
            4,
            r#"<tie type="start"/><voice>1</voice><staff>1</staff>"#
        ),
        pitched(
            "E",
            4,
            4,
            r#"<tie type="stop"/><voice>5</voice><staff>2</staff>"#
        ),
    );
    let score = score::parse_musicxml(&xml).unwrap();
    let notes = Segment::resolve(&score, "1-3")
        .unwrap()
        .expected_notes(&score);
    let q = score::Q::from_integer;
    let got: Vec<_> = notes
        .iter()
        .map(|n| (n.pitch, n.onset, n.duration))
        .collect();
    // Voice 1's C5 held four beats, voice 2's struck on beat 2 for two; the
    // E4 held through bar 3 though it moves to the lower staff.
    assert_eq!(got, [(72, q(0), q(4)), (72, q(1), q(2)), (64, q(4), q(8))]);
    let continuing: Vec<_> = score
        .notes
        .iter()
        .filter(|n| score.continues_tie(n.id))
        .map(|n| (n.pitch, n.staff, n.voice.as_str()))
        .collect();
    assert_eq!(
        continuing,
        [(Some(72), 1, "1"), (Some(72), 1, "2"), (Some(64), 2, "5")]
    );
}

#[test]
fn a_one_staff_part_in_bass_clef_is_the_left_hand() {
    let xml = one_part(&[
        &format!(
            r#"<attributes><divisions>1</divisions><time><beats>2</beats><beat-type>4</beat-type></time><clef><sign>F</sign><line>4</line></clef></attributes>{}{}"#,
            pitched("C", 3, 1, ""),
            pitched("G", 2, 1, "")
        ),
        &format!(
            r#"<attributes><clef><sign>G</sign><line>2</line></clef></attributes>{}"#,
            pitched("C", 4, 2, "")
        ),
    ]);
    let score = score::parse_musicxml(&xml).unwrap();
    let hands: Vec<_> = score.notes.iter().map(|n| n.hand).collect();
    assert_eq!(hands, [Hand::Left, Hand::Left, Hand::Right]);
    let left = Segment {
        hands: Hands::Left,
        ..Segment::resolve(&score, "1").unwrap()
    };
    assert_eq!(left.expected_notes(&score).len(), 2);
}

/// A piano duet: two parts of two staves each, named as given.
fn duet(first: &str, second: &str) -> String {
    let part = |id: &str, step: &str| {
        format!(
            r#"<part id="{id}"><measure number="1"><attributes><divisions>1</divisions><time><beats>2</beats><beat-type>4</beat-type></time><staves>2</staves></attributes>{}<backup><duration>2</duration></backup>{}</measure></part>"#,
            pitched(step, 5, 2, "<staff>1</staff>"),
            pitched(step, 3, 2, "<staff>2</staff>")
        )
    };
    format!(
        r#"<?xml version="1.0"?><score-partwise><part-list><score-part id="P1"><part-name>{first}</part-name></score-part><score-part id="P2"><part-name>{second}</part-name></score-part></part-list>{}{}</score-partwise>"#,
        part("P1", "C"),
        part("P2", "G")
    )
}

#[test]
fn a_duet_expects_the_primo_and_keeps_the_secondo_as_accompaniment() {
    for (first, second, played) in [
        ("Primo", "Secondo", 0),
        ("Secondo", "Primo", 1),
        ("Piano 1", "Piano 2", 0),
    ] {
        let score = score::parse_musicxml(&duet(first, second)).unwrap();
        assert!(score.unsupported.is_empty(), "{:?}", score.unsupported);
        let roles: Vec<_> = score.parts.iter().map(|p| p.accompaniment).collect();
        assert_eq!(roles, [played != 0, played != 1], "{first}/{second}");
        let notes = Segment::resolve(&score, "1")
            .unwrap()
            .expected_notes(&score);
        // The player's two hands only, on their own staves.
        let step = if played == 0 { "C" } else { "G" };
        let got: Vec<_> = notes
            .iter()
            .map(|n| (pitch_name(n.pitch), n.hand))
            .collect();
        assert_eq!(
            got,
            [
                (format!("{step}5"), Hand::Right),
                (format!("{step}3"), Hand::Left)
            ],
            "{first}/{second}"
        );
        assert_eq!(score.played_notes().count(), 2);
        assert_eq!(score.notes.iter().filter(|n| n.accompaniment).count(), 2);
    }
}

#[test]
fn a_duet_reads_repeats_endings_and_time_from_either_part() {
    // Three bars: the secondo writes no structure at all; the primo, its
    // second part, starts in 3/4 and repeats bar 1 with a first and second
    // ending.
    let bar = |n: u32, attrs: &str, open: &str, close: &str| {
        format!(
            r#"<measure number="{n}">{attrs}{open}{}<backup><duration>3</duration></backup>{}{close}</measure>"#,
            pitched("C", 5, 3, "<staff>1</staff>"),
            pitched("C", 3, 3, "<staff>2</staff>")
        )
    };
    let secondo_attrs = "<attributes><divisions>1</divisions><staves>2</staves></attributes>";
    let primo_attrs = "<attributes><divisions>1</divisions><time><beats>3</beats><beat-type>4</beat-type></time><staves>2</staves></attributes>";
    let secondo = [
        bar(1, secondo_attrs, "", ""),
        bar(2, "", "", ""),
        bar(3, "", "", ""),
    ]
    .concat();
    let primo = [
        bar(1, primo_attrs, r#"<barline location="left"><repeat direction="forward"/></barline>"#, ""),
        bar(
            2,
            "",
            r#"<barline location="left"><ending number="1" type="start"/></barline>"#,
            r#"<barline location="right"><ending number="1" type="stop"/><repeat direction="backward"/></barline>"#,
        ),
        bar(
            3,
            "",
            r#"<barline location="left"><ending number="2" type="start"/></barline>"#,
            r#"<barline location="right"><ending number="2" type="stop"/></barline>"#,
        ),
    ]
    .concat();
    let xml = format!(
        r#"<?xml version="1.0"?><score-partwise><part-list><score-part id="P1"><part-name>Secondo</part-name></score-part><score-part id="P2"><part-name>Primo</part-name></score-part></part-list><part id="P1">{secondo}</part><part id="P2">{primo}</part></score-partwise>"#
    );
    let score = score::parse_musicxml(&xml).unwrap();
    assert!(score.unsupported.is_empty(), "{:?}", score.unsupported);
    let times: Vec<_> = score
        .measures
        .iter()
        .map(|m| (m.time.beats, m.time.beat_type))
        .collect();
    assert_eq!(times, [(3, 4); 3]);
    assert!(score.measures[0].forward_repeat);
    assert_eq!(score.measures[1].backward_repeat, Some(2));
    assert_eq!(score.measures[1].endings, [1]);
    assert_eq!(score.measures[2].endings, [2]);
    let order: Vec<_> = score.unfolded.iter().map(|u| u.measure).collect();
    assert_eq!(order, [0, 1, 0, 2]);
    // Segments defined under version 2 keep the bars they had then.
    let v2 = score::parse_musicxml_as(&xml, 2).unwrap();
    let order: Vec<_> = v2.unfolded.iter().map(|u| u.measure).collect();
    assert_eq!(order, [0, 1, 2]);
}

#[test]
fn a_time_signature_changed_within_a_bar_holds_from_the_next_bar() {
    // Bar 1 is 4/4 and changes to 3/4 after its note: bar 2 writes no
    // time signature and is in 3/4, under every parser version.
    let xml = one_part(&[
        &format!(
            "<attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time></attributes>{}<attributes><time><beats>3</beats><beat-type>4</beat-type></time></attributes>",
            pitched("C", 4, 4, "")
        ),
        &pitched("D", 4, 3, ""),
        &pitched("E", 4, 3, ""),
    ]);
    for v in 1..=score::PARSER_VERSION {
        let score = score::parse_musicxml_as(&xml, v).unwrap();
        let times: Vec<_> = score.measures.iter().map(|m| m.time.beats).collect();
        assert_eq!(times, [4, 3, 3], "parser version {v}");
    }
}

#[test]
fn two_one_staff_parts_are_still_one_piano() {
    let part = |id: &str, clef: &str, step: &str, octave: u8| {
        format!(
            r#"<part id="{id}"><measure number="1"><attributes><divisions>1</divisions><clef><sign>{clef}</sign></clef></attributes>{}</measure></part>"#,
            pitched(step, octave, 4, "")
        )
    };
    let xml = format!(
        r#"<?xml version="1.0"?><score-partwise><part-list><score-part id="P1"/><score-part id="P2"/></part-list>{}{}</score-partwise>"#,
        part("P1", "G", "E", 4),
        part("P2", "F", "C", 3)
    );
    let score = score::parse_musicxml(&xml).unwrap();
    assert!(score.parts.iter().all(|p| !p.accompaniment));
    let hands: Vec<_> = score.notes.iter().map(|n| n.hand).collect();
    assert_eq!(hands, [Hand::Right, Hand::Left]);
}

#[test]
fn tempo_markings_are_kept_in_order_and_found_in_playing_order() {
    let tempo = |bpm: u32| {
        format!(
            r#"<direction><direction-type><words>T</words></direction-type><sound tempo="{bpm}"/></direction>"#
        )
    };
    let xml = one_part(&[
        &format!(
            r#"<attributes><divisions>1</divisions><time><beats>2</beats><beat-type>4</beat-type></time></attributes>{}{}"#,
            tempo(80),
            pitched("C", 4, 2, "")
        ),
        &pitched("D", 4, 2, ""),
        &format!(
            "{}{}{}",
            pitched("E", 4, 1, ""),
            tempo(120),
            pitched("F", 4, 1, "")
        ),
    ]);
    let score = score::parse_musicxml(&xml).unwrap();
    let q = score::Q::from_integer;
    assert_eq!(score.tempo_bpm, Some(80.0));
    let marks: Vec<_> = score
        .tempos
        .iter()
        .map(|t| (t.measure, t.offset, t.bpm))
        .collect();
    assert_eq!(marks, [(0, q(0), 80.0), (2, q(1), 120.0)]);
    assert_eq!(score.tempo_at(1, q(0)), Some(80.0));
    assert_eq!(score.tempo_at(2, q(0)), Some(80.0));
    assert_eq!(score.tempo_at(2, q(1)), Some(120.0));
    // Bars 2-3: the change comes a bar and a beat in.
    assert_eq!(score.tempo_changes(1, 2), [(q(3), 120.0)]);
    assert!(score.tempo_changes(0, 1).is_empty());
}

#[test]
fn bars_key_names_written_measures_and_passes() {
    let (score, _) = load_file(&corpus("repeat_endings.musicxml")).unwrap();
    let all = Segment::resolve(&score, "all").unwrap();
    let key = all.bars_key(&score);
    assert_eq!(key.split(' ').count(), score.unfolded.len());
    assert!(key.starts_with("0.1 "), "{key}");
    assert!(key.contains(".2"), "{key}");
}

#[test]
fn an_accompaniments_notation_does_not_block_the_players_bars() {
    // An ornament and a grace note in the secondo's bar 1, a fermata in the
    // primo's.
    let secondo = r#"<note><grace/><pitch><step>A</step><octave>3</octave></pitch><staff>1</staff></note><note><pitch><step>G</step><octave>3</octave></pitch><duration>2</duration><staff>1</staff><notations><ornaments><trill-mark/></ornaments></notations></note>"#;
    let primo = r#"<note><pitch><step>C</step><octave>5</octave></pitch><duration>2</duration><staff>1</staff><notations><fermata/></notations></note>"#;
    let xml = format!(
        r#"<?xml version="1.0"?><score-partwise><part-list><score-part id="P1"><part-name>Secondo</part-name></score-part><score-part id="P2"><part-name>Primo</part-name></score-part></part-list>
<part id="P1"><measure number="1"><attributes><divisions>1</divisions><staves>2</staves></attributes>{secondo}</measure></part>
<part id="P2"><measure number="1"><attributes><divisions>1</divisions><staves>2</staves></attributes>{primo}</measure></part></score-partwise>"#
    );
    let score = score::parse_musicxml(&xml).unwrap();
    let what: Vec<_> = score.unsupported.iter().map(|u| u.what.as_str()).collect();
    assert_eq!(what, ["fermata"]);
}

#[test]
fn one_staff_parts_named_for_a_duet_are_not_one_piano() {
    let part = |id: &str, step: &str| {
        format!(
            r#"<part id="{id}"><measure number="1"><attributes><divisions>1</divisions><clef><sign>G</sign></clef></attributes>{}</measure></part>"#,
            pitched(step, 5, 4, "")
        )
    };
    for (first, second, played) in [
        ("Secondo", "Primo", 1),
        ("Primo", "Piano", 0),
        ("Flute", "Secondo", 0),
    ] {
        let xml = format!(
            r#"<?xml version="1.0"?><score-partwise><part-list><score-part id="P1"><part-name>{first}</part-name></score-part><score-part id="P2"><part-name>{second}</part-name></score-part></part-list>{}{}</score-partwise>"#,
            part("P1", "C"),
            part("P2", "E")
        );
        let score = score::parse_musicxml(&xml).unwrap();
        let roles: Vec<_> = score.parts.iter().map(|p| p.accompaniment).collect();
        assert_eq!(roles, [played != 0, played != 1], "{first}/{second}");
        let notes: Vec<_> = score.played_notes().map(|n| (n.part, n.hand)).collect();
        assert_eq!(notes, [(played, Hand::Right)], "{first}/{second}");
    }
}

#[test]
fn visits_count_each_pass_of_a_written_measure() {
    let (score, _) = load_file(&corpus("repeat_endings.musicxml")).unwrap();
    for m in 0..score.measures.len() {
        let scanned = score.unfolded.iter().filter(|u| u.measure == m).count() as u32;
        assert_eq!(score.visits(m), scanned, "measure {m}");
    }
    assert!((0..score.measures.len()).any(|m| score.visits(m) > 1));
    // A copy reads the same, whether or not the original was read first.
    let whole = Segment::resolve(&score, "all").unwrap();
    let copy = score.clone();
    assert_eq!(whole.expected_notes(&copy), whole.expected_notes(&score));
}
