//! The Auto-schedule session wrapper on a real event log, written by the
//! practice pipeline: what the desktop app's session view gets.

use chrono::{Duration, Local};
use learner::At;
use practice::pipeline::{save_take, TakeSettings};
use practice::repertoire;
use schedule::session::{Action, SessionEnd, StepKind, StepPhase};
use schedule::{overview, skips, AutoSession};
use std::path::Path;
use store::{Guidance, PieceStatus, Store};

fn take_file() -> midi_io::RawTake {
    midi_io::RawTake::load(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../apps/desktop/test/takes/schumann-op68-18-5-8.json"),
    )
    .unwrap()
}

/// Now, as the app reads it once per call: a minute on, so takes saved by
/// the pipeline a moment ago are in.
fn at() -> At {
    At::local(Local::now() + Duration::minutes(1))
}

struct Lib {
    st: Store,
    piece_id: i64,
    /// The segments by bars (`1-4`, `5-8`, … and `all`).
    segments: Vec<(String, i64)>,
}

impl Lib {
    fn new(status: PieceStatus) -> Lib {
        let st = Store::open_in_memory().unwrap();
        let p = &repertoire::pick(&["schumann-op68-18".into()], false).unwrap()[0];
        let added = repertoire::add_piece(&st, p).unwrap();
        let piece_id = st.pieces().unwrap()[0].id;
        if status != PieceStatus::Paused {
            practice::items::set_piece_status(&st, piece_id, status).unwrap();
        }
        Lib {
            st,
            piece_id,
            segments: added.iter().map(|a| (a.bars.clone(), a.id)).collect(),
        }
    }

    fn id(&self, bars: &str) -> i64 {
        self.segments.iter().find(|(b, _)| b == bars).unwrap().1
    }

    /// Every expected note of `item` at its target tempo, in a wait-mode
    /// take: a completed pass.
    fn wait_pass(&mut self, item: i64) -> i64 {
        let l = practice::pipeline::load_segment(&self.st, item).unwrap();
        let ms_per_quarter = 60_000.0 / l.row.target_bpm;
        let mut messages = Vec::new();
        for n in l.segment.expected_notes(&l.score) {
            let q = *n.onset.numer() as f64 / *n.onset.denom() as f64;
            let on = (1000.0 + q * ms_per_quarter) * 1000.0;
            messages.push(midi_io::TimedMessage {
                t_us: on as u64,
                bytes: vec![0x90, n.pitch, 64],
            });
            messages.push(midi_io::TimedMessage {
                t_us: (on + 0.8 * ms_per_quarter * 1000.0) as u64,
                bytes: vec![0x80, n.pitch, 0],
            });
        }
        messages.sort_by_key(|m| (m.t_us, m.bytes[0] == 0x90));
        let end_us = messages.last().unwrap().t_us + 1_000_000;
        let raw = midi_io::RawTake {
            device: None,
            messages,
            end_us,
            capture_failure: None,
        };
        let s = TakeSettings {
            guidance: Guidance::Wait,
            source: "test".into(),
            ..Default::default()
        };
        save_take(&mut self.st, item, raw, &s).unwrap().take_id
    }

    /// Play `item` (with the fixture take) as the step says, and return
    /// the take's id.
    fn play(&mut self, item: i64, cold: bool, guidance: Guidance) -> i64 {
        let s = TakeSettings {
            cold,
            guidance,
            source: "test".into(),
            ..Default::default()
        };
        save_take(&mut self.st, item, take_file(), &s)
            .unwrap()
            .take_id
    }
}

#[test]
fn the_home_screen_shows_health_and_an_empty_state_while_all_is_paused() {
    let lib = Lib::new(PieceStatus::Paused);
    let l = learner::load(&lib.st, at()).unwrap();
    let home = overview::home(&lib.st, &l).unwrap();
    assert_eq!(home.empty, Some(overview::Empty::AllPaused));
    assert_eq!(home.health, Default::default());
    assert_eq!(home.budgets, [10, 15, 20, 30]);
    assert_eq!(home.pieces.len(), 1);
    assert!(home.pieces[0].title.contains("Reaper"));

    practice::items::set_piece_status(&lib.st, lib.piece_id, PieceStatus::Active).unwrap();
    let l = learner::load(&lib.st, at()).unwrap();
    let home = overview::home(&lib.st, &l).unwrap();
    assert_eq!(home.empty, None);
    assert!(home.health.not_started > 0);
    assert_eq!(home.weekly_minutes, 0.0);

    let empty = Store::open_in_memory().unwrap();
    let l = learner::load(&empty, at()).unwrap();
    assert_eq!(
        overview::home(&empty, &l).unwrap().empty,
        Some(overview::Empty::NoPieces)
    );
}

#[test]
fn a_new_segment_is_probed_first_and_can_start_on_the_ladder() {
    let mut lib = Lib::new(PieceStatus::Active);
    let mut s = AutoSession::start(&lib.st, at(), 15.0).unwrap();
    let v = s.view(&lib.st, at()).unwrap();
    let step = v.step.unwrap();
    assert_eq!(step.kind, StepKind::Probe);
    assert_eq!(
        step.base_id,
        lib.id("1-4"),
        "the first segment in score order"
    );
    assert!(step.cold && !step.metronome);
    assert!(step.reason.contains("cold probe"), "{}", step.reason);
    assert!(step.can_step_down && !step.can_step_up && step.can_archive);
    assert_eq!(step.ladder.iter().filter(|l| l.current).count(), 1);
    assert!(step.piece_title.contains("Reaper"));
    assert_eq!(v.takes, 0);
    assert!(v.remaining_secs > 14.0 * 60.0);

    // "Start on ladder": the bottom step, warm, with the metronome.
    let v = s.act(&lib.st, at(), Action::StepDown).unwrap();
    let step = v.step.unwrap();
    assert_eq!(step.kind, StepKind::Acquisition);
    assert_eq!(step.base_id, lib.id("1-4"));
    assert!(step.tempo_percent < 100 && step.metronome && !step.cold);
    assert_ne!(step.item_id, step.base_id, "a variant is played");
    assert!(step.ladder[0].current);

    // A take of it is recorded and the block goes on.
    let take = lib.play(step.item_id, false, Guidance::Metronome);
    let v = s
        .act(&lib.st, at(), Action::Record { take_id: take })
        .unwrap();
    assert_eq!((v.takes, v.items), (1, 1));
    // Recording the same take twice counts it once.
    let v = s
        .act(&lib.st, at(), Action::Record { take_id: take })
        .unwrap();
    assert_eq!(v.takes, 1);
    let l = learner::load(&lib.st, at()).unwrap();
    assert_ne!(
        l.item(lib.id("1-4")).unwrap().regime,
        learner::Regime::Unseen
    );

    // Pick a variant, then step up from it.
    let v = s
        .act(
            &lib.st,
            at(),
            Action::Choose {
                hands: score::Hands::Both,
                tempo_percent: 60,
            },
        )
        .unwrap();
    let step = v.step.unwrap();
    assert_eq!((step.hands, step.tempo_percent), (score::Hands::Both, 60));
    assert!(step.reason.contains("(chosen)"), "{}", step.reason);
    let v = s.act(&lib.st, at(), Action::StepUp).unwrap();
    assert_eq!(v.step.unwrap().tempo_percent, 80);
    assert!(s
        .act(
            &lib.st,
            at(),
            Action::Choose {
                hands: score::Hands::Both,
                tempo_percent: 70,
            },
        )
        .is_err());
}

#[test]
fn skips_last_the_practice_day_across_sessions() {
    let lib = Lib::new(PieceStatus::Active);
    let now = at();
    let mut s = AutoSession::start(&lib.st, now, 15.0).unwrap();
    let first = s.view(&lib.st, now).unwrap().step.unwrap();
    let v = s.act(&lib.st, now, Action::Skip).unwrap();
    assert_eq!(v.skipped, 1);
    let second = v.step.unwrap();
    assert_ne!(second.base_id, first.base_id);
    assert_eq!(skips::load(&lib.st, now.today), [first.base_id].into());

    // Another session the same day leaves it out too.
    let mut again = AutoSession::start(&lib.st, now, 10.0).unwrap();
    let v = again.view(&lib.st, now).unwrap();
    assert_eq!(v.skipped, 1);
    assert_ne!(v.step.unwrap().base_id, first.base_id);
    let l = learner::load(&lib.st, now).unwrap();
    assert_eq!(overview::home(&lib.st, &l).unwrap().skipped_today, 1);

    // A skip made past 4 a.m. in that session counts for the new day.
    // (A minute on, but past the day boundary.)
    let later = At::new(
        now.now + Duration::minutes(1),
        now.today + Duration::days(1),
    );
    let skipped_later = again.act(&lib.st, later, Action::Skip).unwrap();
    assert!(skipped_later.skipped >= 2);
    assert_eq!(skips::load(&lib.st, later.today).len(), 1);
    assert!(skips::load(&lib.st, now.today).is_empty());

    // The next practice day it is back.
    let tomorrow = At::new(now.now + Duration::days(1), now.today + Duration::days(1));
    let after = At::new(
        tomorrow.now + Duration::days(1),
        tomorrow.today + Duration::days(1),
    );
    let mut next_day = AutoSession::start(&lib.st, after, 10.0).unwrap();
    let v = next_day.view(&lib.st, after).unwrap();
    assert_eq!(v.skipped, 0);
    assert_eq!(v.step.unwrap().base_id, first.base_id);
}

#[test]
fn a_tempo_change_or_an_archive_replans() {
    let lib = Lib::new(PieceStatus::Active);
    let mut s = AutoSession::start(&lib.st, at(), 15.0).unwrap();
    let step = s.view(&lib.st, at()).unwrap().step.unwrap();
    let target = step.target_bpm;
    let v = s
        .act(&lib.st, at(), Action::Tempo { bpm: target - 4.0 })
        .unwrap();
    let after = v.step.unwrap();
    assert_eq!(after.base_id, step.base_id, "the same segment, slower");
    assert_eq!(after.target_bpm, target - 4.0);
    assert_eq!(
        lib.st.segment(step.base_id).unwrap().target_bpm,
        target - 4.0
    );
    assert!(s.act(&lib.st, at(), Action::Tempo { bpm: 0.0 }).is_err());

    let v = s.act(&lib.st, at(), Action::Archive).unwrap();
    assert!(lib.st.segment(step.base_id).unwrap().archived);
    assert_ne!(v.step.unwrap().base_id, step.base_id);
}

#[test]
fn a_session_that_runs_dry_offers_extras_and_the_closer() {
    // Only the whole piece is left: its first review, then the play-through.
    let mut lib = Lib::new(PieceStatus::Active);
    let whole = lib.id("all");
    for (bars, id) in lib.segments.clone() {
        if bars != "all" {
            practice::items::archive_segment(&lib.st, id).unwrap();
        }
    }
    let mut s = AutoSession::start(&lib.st, at(), 20.0).unwrap();
    let step = s.view(&lib.st, at()).unwrap().step.unwrap();
    assert_eq!((step.kind, step.base_id), (StepKind::ColdReview, whole));
    assert!(!step.can_archive, "a whole piece is paused, not archived");
    assert!(s.act(&lib.st, at(), Action::Archive).is_err());
    let take = lib.play(whole, true, Guidance::None);
    let v = s
        .act(&lib.st, at(), Action::Record { take_id: take })
        .unwrap();

    // Nothing else: the play-through closes, for want of anything more.
    let step = v.step.clone().unwrap_or_else(|| panic!("{v:#?}"));
    assert_eq!(step.kind, StepKind::PlayThrough);
    assert_eq!(step.phase, StepPhase::Closer);
    assert!(!step.cold && !step.metronome);
    let take = lib.play(whole, false, Guidance::None);
    let v = s
        .act(&lib.st, at(), Action::Record { take_id: take })
        .unwrap();
    assert!(v.step.is_none());
    assert_eq!(v.end, Some(SessionEnd::NothingToOffer));
    assert_eq!(v.message.as_deref(), Some("All caught up for today."));
    assert!(!v.suggest_activate);
    let extra = v
        .extras
        .iter()
        .find(|e| e.kind == StepKind::PlayThrough)
        .expect("one more play-through is on offer")
        .clone();
    assert_eq!(extra.phase, StepPhase::Extra);

    // An extra starts only when picked.
    let v = s
        .act(
            &lib.st,
            at(),
            Action::Extra {
                base_id: extra.base_id,
                kind: extra.kind,
            },
        )
        .unwrap();
    let step = v.step.unwrap();
    assert_eq!(step.phase, StepPhase::Extra);
    assert!(step.reason.starts_with("Extra · "), "{}", step.reason);
}

#[test]
fn with_every_piece_paused_the_session_suggests_activating_a_piece() {
    let lib = Lib::new(PieceStatus::Paused);
    let mut s = AutoSession::start(&lib.st, at(), 10.0).unwrap();
    let v = s.view(&lib.st, at()).unwrap();
    assert!(v.step.is_none());
    assert_eq!(v.end, Some(SessionEnd::NothingToOffer));
    assert!(v.suggest_activate);
    assert!(v.message.unwrap().contains("every piece is paused"));
    assert!(AutoSession::start(&lib.st, at(), 0.0).is_err());
    assert!(AutoSession::start(&lib.st, at(), 0.5).is_err());
}

#[test]
fn a_maintaining_only_library_is_just_caught_up() {
    // Nothing learnt yet to review: the session runs dry at once, without
    // asking for an Active piece.
    let lib = Lib::new(PieceStatus::Maintaining);
    let mut s = AutoSession::start(&lib.st, at(), 10.0).unwrap();
    let v = s.view(&lib.st, at()).unwrap();
    assert!(v.step.is_none());
    assert_eq!(v.end, Some(SessionEnd::NothingToOffer));
    assert!(!v.suggest_activate);
    assert_eq!(v.message.as_deref(), Some("All caught up for today."));
    // At most a quiet line about new material.
    assert_eq!(
        v.hint.as_deref(),
        Some("Mark a piece Active to learn something new.")
    );
}

#[test]
fn a_session_can_be_saved_and_resumed() {
    let lib = Lib::new(PieceStatus::Active);
    let mut s = AutoSession::start(&lib.st, at(), 15.0).unwrap();
    let v = s.view(&lib.st, at()).unwrap();
    let json = serde_json::to_string(&s).unwrap();
    let mut back: AutoSession = serde_json::from_str(&json).unwrap();
    assert_eq!(back.view(&lib.st, at()).unwrap().step, v.step);

    // Kept in the profile, it survives quitting the app, for its day.
    assert!(AutoSession::resume(&lib.st, at()).is_none());
    s.save(&lib.st).unwrap();
    let mut kept = AutoSession::resume(&lib.st, at()).unwrap();
    assert_eq!(kept.view(&lib.st, at()).unwrap().step, v.step);
    let now = at();
    let tomorrow = At::new(now.now + Duration::days(1), now.today + Duration::days(1));
    assert!(AutoSession::resume(&lib.st, tomorrow).is_none());
    AutoSession::forget(&lib.st).unwrap();
    assert!(AutoSession::resume(&lib.st, at()).is_none());
}

#[test]
fn the_plan_preview_ends_and_says_why() {
    let lib = Lib::new(PieceStatus::Active);
    let p = schedule::preview(&lib.st, at(), 15.0).unwrap();
    assert!(!p.steps.is_empty());
    assert!(p.end.is_some());
    assert_eq!(p.steps[0].step.kind, StepKind::Probe);
    assert!(p.planned_secs > 0.0 && p.planned_secs <= 16.0 * 60.0);
    // A preview writes nothing.
    assert!(lib.st.takes(None).unwrap().is_empty());
}

#[test]
fn an_again_at_60_suggests_wait_mode_and_a_wait_pass_brings_back_timed_60() {
    // docs/DESIGN.md, Basic wait mode; #30 part 3.
    let mut lib = Lib::new(PieceStatus::Active);
    let mut s = AutoSession::start(&lib.st, at(), 30.0).unwrap();
    let probe = s.view(&lib.st, at()).unwrap().step.unwrap();
    assert_eq!(probe.kind, StepKind::Probe);
    // The fixture take falls apart on these bars: Again, onto the ladder.
    let take = lib.play(probe.item_id, true, Guidance::None);
    let step = s
        .act(&lib.st, at(), Action::Record { take_id: take })
        .unwrap()
        .step
        .unwrap();
    assert_eq!((step.base_id, step.tempo_percent), (probe.base_id, 60));
    assert!(!step.wait_mode && step.metronome);

    // Again at a timed 60 % step: wait mode is suggested, the metronome off.
    let take = lib.play(step.item_id, false, Guidance::Metronome);
    let v = s
        .act(&lib.st, at(), Action::Record { take_id: take })
        .unwrap();
    let wait = v.step.unwrap();
    assert_eq!((wait.base_id, wait.tempo_percent), (probe.base_id, 60));
    assert!(wait.wait_mode && !wait.metronome, "{wait:?}");
    assert!(
        wait.reason.contains("wait mode suggested"),
        "{}",
        wait.reason
    );

    // A completed wait-mode pass: the same 60 % step, timed again.
    let take = lib.wait_pass(wait.item_id);
    let l = learner::load(&lib.st, at()).unwrap();
    assert!(!l.item(probe.base_id).unwrap().wait_suggested);
    let v = s
        .act(&lib.st, at(), Action::Record { take_id: take })
        .unwrap();
    let timed = v.step.unwrap();
    assert_eq!(
        (timed.base_id, timed.item_id),
        (probe.base_id, wait.item_id)
    );
    assert!(!timed.wait_mode && timed.metronome, "{timed:?}");
}

#[test]
fn a_grade_corrected_in_the_report_drives_the_session() {
    // The same start as the wait-mode test: an Again at timed 60 %, but the
    // player says Good in the report before leaving it.
    let mut lib = Lib::new(PieceStatus::Active);
    let mut s = AutoSession::start(&lib.st, at(), 30.0).unwrap();
    let probe = s.view(&lib.st, at()).unwrap().step.unwrap();
    let take = lib.play(probe.item_id, true, Guidance::None);
    let step = s
        .act(&lib.st, at(), Action::Record { take_id: take })
        .unwrap()
        .step
        .unwrap();
    assert_eq!(step.tempo_percent, 60);
    let take = lib.play(step.item_id, false, Guidance::Metronome);
    let graded = lib
        .st
        .evaluations(take)
        .unwrap()
        .last()
        .unwrap()
        .record
        .rating
        .clone();
    assert_eq!(graded.as_deref(), Some("again"));
    practice::app::review_take(&lib.st, take, Some(eval::Rating::Good), &[], Vec::new()).unwrap();
    let v = s
        .act(&lib.st, at(), Action::Record { take_id: take })
        .unwrap();

    // No wait mode: the ladder went up past the step played.
    let l = learner::load(&lib.st, at()).unwrap();
    let item = l.item(probe.base_id).unwrap();
    assert!(!item.wait_suggested);
    assert_ne!(
        item.step.map(|s| (s.hands, s.tempo_percent)),
        Some((step.hands, 60))
    );
    assert!(v.step.is_none_or(|n| !n.wait_mode));
}
