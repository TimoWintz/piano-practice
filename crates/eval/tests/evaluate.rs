use eval::{evaluate, Finding, Outcome, Rating, Thresholds};
use midi_io::{RawTake, TimedMessage};
use score::{load_file, ExpectedNote, Hand, Segment};
use std::path::PathBuf;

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
    // Every other beat 65 ms late: about 8% of a beat off the local pulse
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
        why.contains("of a beat on average (Easy allows 6%)"),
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
