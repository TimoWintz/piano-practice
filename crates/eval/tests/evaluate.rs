use eval::{evaluate, Finding, Outcome, Rating, Thresholds};
use midi_io::{RawTake, TimedMessage};
use score::{load_file, ExpectedNote, Hand, NoteId, OccurrenceId, Position, Segment, Q};
use std::path::PathBuf;

/// A right-hand line of quarter notes in 4/4, one pitch per onset.
fn quarters(pitches: &[u8]) -> Vec<ExpectedNote> {
    pitches
        .iter()
        .enumerate()
        .map(|(i, &pitch)| ExpectedNote {
            occurrence: OccurrenceId {
                note: NoteId(i as u32),
                pass: 1,
            },
            pitch,
            hand: Hand::Right,
            onset: Q::from_integer(i as i64),
            duration: Q::from_integer(1),
            staccato: false,
            measure: i / 4,
            position: Position {
                bar: (i / 4 + 1).to_string(),
                beat: (i % 4 + 1) as f64,
                pass: 1,
                repeated: false,
                unfolded_measure: i / 4,
            },
        })
        .collect()
}

fn five_finger() -> Vec<ExpectedNote> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/scores/five_finger_c.musicxml");
    let (score, _) = load_file(&path).unwrap();
    Segment::resolve(&score, "all")
        .unwrap()
        .expected_notes(&score)
}

/// Render expected notes at `bpm`, shifting each note by `offset(note)` ms.
fn render(notes: &[ExpectedNote], bpm: f64, offset: impl Fn(&ExpectedNote) -> f64) -> RawTake {
    let q_ms = 60000.0 / bpm;
    let mut msgs = Vec::new();
    for n in notes {
        let on = 500.0 + score::q_to_f64(n.onset) * q_ms + offset(n);
        let off = on + score::q_to_f64(n.duration) * q_ms * 0.9;
        msgs.push(TimedMessage {
            t_us: (on * 1000.0) as u64,
            bytes: vec![0x90, n.pitch, 64],
        });
        msgs.push(TimedMessage {
            t_us: (off * 1000.0) as u64,
            bytes: vec![0x80, n.pitch, 0],
        });
    }
    msgs.sort_by_key(|m| (m.t_us, m.bytes[0] == 0x90));
    let end_us = msgs.last().unwrap().t_us + 500_000;
    RawTake {
        device: None,
        messages: msgs,
        end_us,
        capture_failure: None,
    }
}

#[test]
fn empty_take_is_ungraded() {
    let e = evaluate(
        &five_finger(),
        &RawTake::default(),
        100.0,
        &Thresholds::default(),
    );
    assert!(matches!(e.outcome, Outcome::Ungraded { .. }));
    assert!(e.passages.is_empty());
}

#[test]
fn evaluation_is_deterministic() {
    let notes = five_finger();
    let take = render(
        &notes,
        97.0,
        |n| if n.hand == Hand::Left { 15.0 } else { 0.0 },
    );
    let a = evaluate(&notes, &take, 100.0, &Thresholds::default());
    let b = evaluate(&notes, &take, 100.0, &Thresholds::default());
    assert_eq!(a, b);
    assert_eq!(
        serde_json::to_string(&a).unwrap(),
        serde_json::to_string(&b).unwrap()
    );
}

#[test]
fn late_left_hand_is_asynchrony_not_errors() {
    let notes = five_finger();
    let take = render(
        &notes,
        100.0,
        |n| if n.hand == Hand::Left { 50.0 } else { 0.0 },
    );
    let e = evaluate(&notes, &take, 100.0, &Thresholds::default());
    assert!(e.findings.is_empty(), "{:?}", e.findings);
    assert_eq!(e.outcome.rating(), Some(Rating::Good));
    let sync = e.metrics.hand_sync_mean_abs_ms.unwrap();
    assert!((sync - 50.0).abs() < 1.0, "{sync}");
}

#[test]
fn ritardando_is_not_a_hesitation_but_a_held_breath_is() {
    let notes = five_finger();
    // Gradually slowing by up to 15% over the piece.
    let gradual = render(&notes, 100.0, |n| {
        let q = score::q_to_f64(n.onset);
        q * q * 600.0 * 0.15 / (2.0 * 16.0)
    });
    let e = evaluate(&notes, &gradual, 100.0, &Thresholds::default());
    assert!(
        !e.findings
            .iter()
            .any(|f| matches!(f, Finding::Hesitation { .. })),
        "{:?}",
        e.findings
    );

    // A 300 ms catch before bar 3 beat 2 (a 600 ms written interval).
    let breath = render(&notes, 100.0, |n| {
        if score::q_to_f64(n.onset) >= 9.0 {
            300.0
        } else {
            0.0
        }
    });
    let e = evaluate(&notes, &breath, 100.0, &Thresholds::default());
    let h: Vec<_> = e
        .findings
        .iter()
        .filter(|f| f.kind() == "hesitation")
        .collect();
    assert_eq!(h.len(), 1, "{:?}", e.findings);
    assert_eq!(
        (h[0].position().bar.as_str(), h[0].position().beat),
        ("3", 2.0)
    );
}

#[test]
fn segment_without_notes_does_not_panic() {
    let notes = five_finger();
    let take = render(&notes[..1], 100.0, |_| 0.0);
    let e = evaluate(&[], &take, 100.0, &Thresholds::default());
    assert!(matches!(e.outcome, Outcome::Ungraded { .. }));
    assert!(e.findings.is_empty());
    assert_eq!(e.metrics.played_notes, 1);
}

#[test]
fn two_onsets_played_evenly_slower_is_not_a_hesitation() {
    // Bar 1 beats 1 and 2 (C4 with C3, then D4), at 70 bpm for a 100 bpm target.
    let notes: Vec<ExpectedNote> = five_finger()
        .into_iter()
        .filter(|n| n.position.bar == "1" && n.position.beat <= 2.0)
        .collect();
    let take = render(&notes, 70.0, |_| 0.0);
    let e = evaluate(&notes, &take, 100.0, &Thresholds::default());
    assert!(e.findings.is_empty(), "{:?}", e.findings);
    assert_eq!(e.outcome.rating(), Some(Rating::Hard));
}

#[test]
fn invalid_target_tempo_is_ungraded() {
    let notes = five_finger();
    let take = render(&notes, 100.0, |_| 0.0);
    for bpm in [0.0, -10.0, f64::NAN] {
        let e = evaluate(&notes, &take, bpm, &Thresholds::default());
        assert!(
            matches!(e.outcome, Outcome::Ungraded { .. }),
            "{bpm}: {:?}",
            e.outcome
        );
        assert_eq!(e.metrics.tempo_ratio, None);
    }
}

#[test]
fn the_local_tempo_and_offsets_are_what_evenness_is_measured_from() {
    let notes = five_finger();
    let e = evaluate(
        &notes,
        &render(&notes, 110.0, |_| 0.0),
        100.0,
        &Thresholds::default(),
    );
    assert_eq!(e.outcome.rating(), Some(Rating::Easy));
    let timed: Vec<_> = e
        .alignment
        .groups
        .iter()
        .filter(|g| g.residual_quarters.is_some())
        .collect();
    assert!(!timed.is_empty());
    for g in &timed {
        let bpm = g.local_bpm.unwrap();
        assert!(
            (bpm - 110.0).abs() < 1.0,
            "local tempo {bpm} at {}",
            g.position
        );
    }
    let rms = (timed
        .iter()
        .map(|g| g.residual_quarters.unwrap().powi(2))
        .sum::<f64>()
        / timed.len() as f64)
        .sqrt();
    assert!((rms - e.metrics.timing_rms_quarters.unwrap()).abs() < 0.002);
}

#[test]
fn uneven_timing_says_by_how_much_it_missed_easy() {
    let notes = five_finger();
    // Every other beat 65 ms late: about 8% of a quarter note off the local pulse
    // at 110 bpm, too little for a hesitation.
    let take = render(&notes, 110.0, |n| {
        if (score::q_to_f64(n.onset).round() as i64) % 2 == 1 {
            65.0
        } else {
            0.0
        }
    });
    let e = evaluate(&notes, &take, 100.0, &Thresholds::default());
    let Outcome::Graded { rating, reasons } = &e.outcome else {
        panic!("ungraded: {:?}", e.outcome)
    };
    assert_eq!(*rating, Rating::Good, "{reasons:?}");
    let why = reasons.join("; ");
    assert!(
        why.contains("of a quarter note on average (Easy allows 6%)"),
        "{why}"
    );
}

#[test]
fn the_local_tempo_starts_afresh_after_a_hesitation_and_a_restart() {
    let notes = five_finger();
    // Everything from beat 9 on comes 1.2 s late: a hesitation there.
    let take = render(&notes, 100.0, |n| {
        if score::q_to_f64(n.onset) >= 9.0 {
            1200.0
        } else {
            0.0
        }
    });
    let e = evaluate(&notes, &take, 100.0, &Thresholds::default());
    let starts: Vec<_> = e.alignment.groups.iter().filter(|g| g.run_start).collect();
    assert_eq!(starts.len(), 1);
    assert_eq!(starts[0].onset_q, 9.0);
    assert!(e
        .findings
        .iter()
        .any(|f| matches!(f, Finding::Hesitation { .. }) && *f.position() == starts[0].position));

    // Broken off in bar 2 on the second pass and started again from bar 1,
    // pass 2: the restart explains the gap, so no hesitation or stop is
    // reported there, but the local tempo still starts afresh after it.
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let (score, _) = load_file(&dir.join("scores/repeat_endings.musicxml")).unwrap();
    let notes = Segment::resolve(&score, "all")
        .unwrap()
        .expected_notes(&score);
    let take = RawTake::load(&dir.join("takes/repeat_restart.json")).unwrap();
    let e = evaluate(&notes, &take, 90.0, &Thresholds::default());
    assert!(e
        .findings
        .iter()
        .any(|f| matches!(f, Finding::Restart { .. })));
    assert!(!e
        .findings
        .iter()
        .any(|f| matches!(f, Finding::Hesitation { .. } | Finding::Stop { .. })));
    let starts: Vec<_> = e.alignment.groups.iter().filter(|g| g.run_start).collect();
    assert_eq!(starts.len(), 1);
    assert_eq!(
        (starts[0].position.bar.as_str(), starts[0].position.pass),
        ("1", 2)
    );
}

#[test]
fn hesitations_close_together_do_not_hide_each_other() {
    // Stumbling through bar 2: a 300 ms catch (half a quarter at 100 bpm)
    // before four of its five onsets. Each of those pauses has others among
    // its neighbours; measured against them it would look like the tempo.
    let notes = quarters(&[
        60, 62, 64, 65, 67, 65, 64, 62, 60, 62, 64, 65, 67, 69, 71, 72,
    ]);
    let catches = [5.0, 6.0, 8.0, 9.0];
    let take = render(&notes, 100.0, |n| {
        let q = score::q_to_f64(n.onset);
        300.0 * catches.iter().filter(|&&c| c <= q).count() as f64
    });
    let e = evaluate(&notes, &take, 100.0, &Thresholds::default());
    let found: Vec<(String, f64, f64)> = e
        .findings
        .iter()
        .filter_map(|f| match f {
            Finding::Hesitation {
                position,
                excess_quarters,
                ..
            } => Some((position.bar.clone(), position.beat, *excess_quarters)),
            _ => None,
        })
        .collect();
    let at: Vec<(&str, f64)> = found
        .iter()
        .map(|(b, beat, _)| (b.as_str(), *beat))
        .collect();
    assert_eq!(
        at,
        [("2", 2.0), ("2", 3.0), ("3", 1.0), ("3", 2.0)],
        "{:?}",
        e.findings
    );
    for (bar, beat, excess) in &found {
        assert!(
            (excess - 0.5).abs() < 0.01,
            "bar {bar} beat {beat}: {excess} quarters"
        );
    }
}

/// Notes as (ms, pitch), each held 400 ms.
fn take_of(notes: &[(f64, u8)]) -> RawTake {
    let mut msgs = Vec::new();
    for &(on, pitch) in notes {
        msgs.push(TimedMessage {
            t_us: (on * 1000.0) as u64,
            bytes: vec![0x90, pitch, 64],
        });
        msgs.push(TimedMessage {
            t_us: ((on + 400.0) * 1000.0) as u64,
            bytes: vec![0x80, pitch, 0],
        });
    }
    msgs.sort_by_key(|m| (m.t_us, m.bytes[0] == 0x90));
    let end_us = msgs.last().unwrap().t_us + 500_000;
    RawTake {
        device: None,
        messages: msgs,
        end_us,
        capture_failure: None,
    }
}

#[test]
fn a_restart_is_found_with_a_slip_in_its_first_notes() {
    let line = [
        60, 62, 64, 65, 67, 69, 71, 72, 71, 69, 67, 65, 64, 62, 60, 62,
    ];
    let notes = quarters(&line);
    // Six notes, a second's pause, then from the top again at 100 bpm.
    let attempt = |first: &[(usize, u8)], stray: Option<u8>| {
        let mut played: Vec<(f64, u8)> = (0..6)
            .map(|i| (500.0 + 600.0 * i as f64, line[i]))
            .collect();
        let again = 500.0 + 600.0 * 6.0 + 1000.0;
        if let Some(p) = stray {
            played.push((again - 300.0, p));
        }
        for (i, &p) in line.iter().enumerate() {
            let p = first.iter().find(|x| x.0 == i).map_or(p, |x| x.1);
            played.push((again + 600.0 * i as f64, p));
        }
        take_of(&played)
    };
    let cases = [
        ("clean", attempt(&[], None)),
        ("first note of the replay wrong", attempt(&[(0, 61)], None)),
        ("third note of the replay wrong", attempt(&[(2, 63)], None)),
        ("a stray note before the replay", attempt(&[], Some(48))),
    ];
    for (what, take) in cases {
        let e = evaluate(&notes, &take, 100.0, &Thresholds::default());
        let kinds: Vec<&str> = e.findings.iter().map(|f| f.kind()).collect();
        let restarts: Vec<_> = e
            .findings
            .iter()
            .filter(|f| matches!(f, Finding::Restart { .. }))
            .collect();
        assert_eq!(restarts.len(), 1, "{what}: {kinds:?}");
        assert_eq!(
            (
                restarts[0].position().bar.as_str(),
                restarts[0].position().beat
            ),
            ("1", 1.0),
            "{what}"
        );
        assert!(
            !kinds
                .iter()
                .any(|k| ["extra_note", "stop", "hesitation"].contains(k)),
            "{what}: {kinds:?}"
        );
        assert_eq!(e.outcome.rating(), Some(Rating::Again), "{what}");
    }
}

#[test]
fn a_restart_with_a_slip_at_the_end_of_the_take_is_found() {
    let line = [
        60, 62, 64, 65, 67, 69, 71, 72, 71, 69, 67, 65, 64, 62, 59, 55,
    ];
    let notes = quarters(&line);
    // All of it, a pause, then from the top again with the third note wrong,
    // and the take ends six notes in: no aligned note follows the replay.
    let mut played: Vec<(f64, u8)> = (0..16)
        .map(|i| (500.0 + 600.0 * i as f64, line[i]))
        .collect();
    let again = 500.0 + 600.0 * 16.0 + 1000.0;
    for (i, &p) in line[..6].iter().enumerate() {
        played.push((again + 600.0 * i as f64, if i == 2 { 63 } else { p }));
    }
    let e = evaluate(&notes, &take_of(&played), 100.0, &Thresholds::default());
    let kinds: Vec<&str> = e.findings.iter().map(|f| f.kind()).collect();
    let restart = e
        .findings
        .iter()
        .find_map(|f| match f {
            Finding::Restart { position, t_ms, .. } => Some((position.clone(), *t_ms)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no restart: {kinds:?}"));
    assert_eq!((restart.0.bar.as_str(), restart.0.beat), ("1", 1.0));
    assert_eq!(restart.1, again);
    assert!(!kinds.contains(&"extra_note"), "{kinds:?}");
    assert_eq!(e.outcome.rating(), Some(Rating::Again));
}

#[test]
fn a_few_stray_notes_after_the_end_are_not_a_restart() {
    let line = [
        60, 62, 64, 65, 67, 69, 71, 72, 71, 69, 67, 65, 64, 62, 59, 55,
    ];
    let notes = quarters(&line);
    // All of it, then four notes that nearly repeat bar 2 from its second
    // beat: not on a downbeat, so not a restart.
    let mut played: Vec<(f64, u8)> = (0..16)
        .map(|i| (500.0 + 600.0 * i as f64, line[i]))
        .collect();
    let after = 500.0 + 600.0 * 16.0 + 1000.0;
    for (i, p) in [69, 71, 73, 71].into_iter().enumerate() {
        played.push((after + 600.0 * i as f64, p));
    }
    let e = evaluate(&notes, &take_of(&played), 100.0, &Thresholds::default());
    let kinds: Vec<&str> = e.findings.iter().map(|f| f.kind()).collect();
    assert_eq!(kinds, ["extra_note"; 4], "{:?}", e.findings);
}

#[test]
fn a_restart_between_rolled_chords_is_not_also_a_pause() {
    // Triads rolled from the bottom, a bar and a half in, then back to the
    // start of bar 3 after a pause: the restart explains the gap even though
    // the chords bounding it are spread out in time.
    let roots = [
        48u8, 50, 52, 53, 55, 57, 59, 60, 62, 64, 65, 67, 69, 71, 72, 74,
    ];
    let mut notes = Vec::new();
    for (i, &r) in roots.iter().enumerate() {
        for (k, d) in [0u8, 4, 7].into_iter().enumerate() {
            let mut n = quarters(&[r + d])[0].clone();
            n.occurrence.note = NoteId((i * 3 + k) as u32);
            n.onset = Q::from_integer(i as i64);
            n.measure = i / 4;
            n.position.bar = (i / 4 + 1).to_string();
            n.position.beat = (i % 4 + 1) as f64;
            n.position.unfolded_measure = i / 4;
            notes.push(n);
        }
    }
    for roll in [0.0, 30.0, 55.0] {
        for (upto, back) in [(10usize, 8usize), (11, 8), (12, 8), (7, 4), (14, 12)] {
            let mut played = Vec::new();
            let mut chord = |t: f64, r: u8| {
                for (k, d) in [0u8, 4, 7].into_iter().enumerate() {
                    played.push((t + roll * k as f64, r + d));
                }
            };
            for (i, &r) in roots[..upto].iter().enumerate() {
                chord(500.0 + 600.0 * i as f64, r);
            }
            let again = 500.0 + 600.0 * upto as f64 + 1200.0;
            for (i, &r) in roots.iter().enumerate().skip(back) {
                chord(again + 600.0 * (i - back) as f64, r);
            }
            let e = evaluate(&notes, &take_of(&played), 100.0, &Thresholds::default());
            let kinds: Vec<&str> = e.findings.iter().map(|f| f.kind()).collect();
            assert_eq!(kinds, ["restart"], "roll {roll}, {upto} then {back}");
        }
    }
}
