//! Each rule of the planner on its own.

mod common;

use common::*;
use domain::{Guidance, PieceStatus};
use eval::Rating::{Again, Good, Hard};
use learner::{Regime, Step};
use planner::{tuning, Kind, Phase, PlanStep, Played, Session};
use score::Hands;
use std::collections::BTreeSet;

const B60: Step = Step::new(Hands::Both, 60);
const B80: Step = Step::new(Hands::Both, 80);
const LH80: Step = Step::new(Hands::Left, 80);

/// Graduate `seg` warm on days `d` and `d + 1` (clean takes of the segment
/// itself, after a probe that put it on the ladder).
fn graduate_warm(sim: &mut Sim, seg: i64, d: i64) {
    sim.go_to_day(d);
    sim.take(seg, Some(Hard), true, Guidance::None);
    sim.take(seg, Some(Good), false, Guidance::None);
    sim.go_to_day(d + 1);
    sim.take(seg, Some(Good), false, Guidance::None);
    assert!(sim.learner().item(seg).unwrap().awaiting_first_review());
}

/// Put `seg` into retention with a clean cold probe on day `d`.
fn learnt(sim: &mut Sim, seg: i64, d: i64) {
    sim.go_to_day(d);
    sim.take(seg, Some(Good), true, Guidance::None);
    assert!(sim.learner().item(seg).unwrap().graduated());
}

fn next(sim: &Sim, s: &mut Session) -> Option<PlanStep> {
    s.next(&sim.learner())
}

#[test]
fn nothing_to_plan_ends_at_once() {
    let mut sim = Sim::new();
    assert_eq!(next(&sim, &mut Session::new(15.0, sim.now)), None);
    sim.piece("p", PieceStatus::Paused, 4, true);
    assert_eq!(next(&sim, &mut Session::new(15.0, sim.now)), None);
    // A Maintaining piece with nothing learnt: nothing to review.
    sim.status(0, PieceStatus::Maintaining);
    assert_eq!(next(&sim, &mut Session::new(15.0, sim.now)), None);
}

#[test]
fn a_new_library_starts_with_a_probe_in_score_order() {
    let mut sim = Sim::new();
    let p = sim.piece("p", PieceStatus::Active, 4, true);
    let first = sim.pieces[p].segments[0];
    // Segment ids run against score order.
    assert!(first > sim.pieces[p].segments[1]);
    let mut s = Session::new(15.0, sim.now);
    let step = next(&sim, &mut s).unwrap();
    assert_eq!(step.kind, Kind::Probe);
    assert_eq!(step.phase, Phase::Core);
    assert_eq!(step.item_id, first);
    assert_eq!(step.step, Step::TOP);
    assert!(step.cold && !step.metronome && !step.wait_mode);
    assert_eq!(step.reason, "New segment · cold probe");
    // Asking again gives the same step.
    assert_eq!(next(&sim, &mut s), Some(step));
}

#[test]
fn a_small_library_fills_the_session_gracefully() {
    let mut sim = Sim::new();
    sim.piece("p", PieceStatus::Active, 1, false);
    let steps = sim.session(10.0, player());
    assert!(!steps.is_empty());
    assert_eq!(steps[0].kind, Kind::Probe);
    // One segment: blocks of it, with nothing else to rotate to.
    assert!(steps.iter().all(|s| s.base_id == steps[0].base_id));
    assert!(steps.iter().all(|s| s.phase != Phase::Opener));
}

#[test]
fn new_segments_are_capped_per_piece_and_day() {
    let mut sim = Sim::new();
    sim.piece("a", PieceStatus::Active, 8, false);
    sim.piece("b", PieceStatus::Active, 8, false);
    // Every probe is Hard, so every new segment enters acquisition.
    let steps = sim.session(30.0, |_, s| {
        Some(if s.kind == Kind::Probe { Hard } else { Good })
    });
    let probes: Vec<&PlanStep> = steps.iter().filter(|s| s.kind == Kind::Probe).collect();
    assert_eq!(probes.len(), tuning::NEW_PER_DAY);
    let pieces: BTreeSet<&str> = probes.iter().map(|s| s.piece.as_str()).collect();
    assert_eq!(
        pieces,
        BTreeSet::from(["a"]),
        "new material stays on the open piece until exhausted"
    );
}

#[test]
fn no_new_segment_while_enough_are_being_learnt() {
    let mut sim = Sim::new();
    let p = sim.piece("a", PieceStatus::Active, 8, false);
    // Start MAX_ACQUIRING segments on earlier days.
    for (i, &seg) in sim.pieces[p].segments.clone()[..tuning::MAX_ACQUIRING]
        .iter()
        .enumerate()
    {
        sim.go_to_day(1 + i as i64 / 2);
        sim.take(seg, Some(Again), true, Guidance::None);
    }
    sim.go_to_day(5);
    let l = sim.learner();
    assert_eq!(
        l.items()
            .filter(|i| i.regime == Regime::Acquisition)
            .count(),
        tuning::MAX_ACQUIRING
    );
    let steps = sim.session(20.0, |_, _| Some(Hard));
    assert!(steps.iter().all(|s| s.kind != Kind::Probe), "{steps:?}");
    assert!(steps.iter().any(|s| s.kind == Kind::Acquisition));
}

#[test]
fn a_maintaining_piece_gets_reviews_only() {
    let mut sim = Sim::new();
    let p = sim.piece("m", PieceStatus::Active, 3, false);
    let segs = sim.pieces[p].segments.clone();
    learnt(&mut sim, segs[0], 1);
    sim.take(segs[1], Some(Hard), true, Guidance::None); // in acquisition
    sim.status(p, PieceStatus::Maintaining);
    sim.go_to_day(8);
    let steps = sim.session(15.0, |_, _| Some(Good));
    assert!(!steps.is_empty());
    assert!(
        steps
            .iter()
            .all(|s| matches!(s.kind, Kind::ColdReview | Kind::PlayThrough)),
        "{steps:?}"
    );
    assert_eq!(steps[0].base_id, segs[0]);
}

#[test]
fn the_opener_is_the_best_known_due_item_then_benefit_per_minute_ranks() {
    let mut sim = Sim::new();
    let p = sim.piece("p", PieceStatus::Active, 3, false);
    let segs = sim.pieces[p].segments.clone();
    // Learnt at different times: the latest is the best known.
    learnt(&mut sim, segs[0], 1);
    learnt(&mut sim, segs[1], 3);
    learnt(&mut sim, segs[2], 4);
    sim.go_to_day(9);
    let l = sim.learner();
    let r = |s: i64| l.item(s).unwrap().retrievability(sim.now).unwrap();
    assert!(r(segs[0]) < r(segs[1]) && r(segs[1]) < r(segs[2]));
    assert!(r(segs[2]) < tuning::REVIEW_BELOW_R);

    let mut s = Session::new(15.0, sim.now);
    let opener = next(&sim, &mut s).unwrap();
    assert_eq!(
        (opener.phase, opener.kind, opener.base_id),
        (Phase::Opener, Kind::ColdReview, segs[2])
    );
    assert!(
        opener
            .reason
            .starts_with("Opener · Cold review · last reviewed 5 days ago"),
        "{}",
        opener.reason
    );
    assert!(opener.cold && !opener.metronome);
    sim.play(&mut s, &opener, Some(Good));
    // Then the most benefit per minute: the one most likely forgotten.
    let second = next(&sim, &mut s).unwrap();
    assert_eq!(
        (second.phase, second.kind, second.base_id),
        (Phase::Core, Kind::ColdReview, segs[0])
    );
    sim.play(&mut s, &second, Some(Good));
    assert_eq!(next(&sim, &mut s).unwrap().base_id, segs[1]);
}

#[test]
fn an_item_reviewed_recently_is_not_reviewed_again() {
    let mut sim = Sim::new();
    let p = sim.piece("p", PieceStatus::Maintaining, 1, false);
    let seg = sim.pieces[p].segments[0];
    learnt(&mut sim, seg, 1);
    // The day after a clean first review: still well known.
    sim.go_to_day(2);
    let steps = sim.session(15.0, |_, _| Some(Good));
    assert!(
        steps.iter().all(|s| s.kind != Kind::ColdReview),
        "{steps:?}"
    );
    // Within a day, never twice.
    sim.go_to_day(6);
    let steps = sim.session(15.0, |_, _| Some(Good));
    let reviews = steps.iter().filter(|s| s.kind == Kind::ColdReview).count();
    assert_eq!(reviews, 1, "{steps:?}");
}

#[test]
fn the_first_review_after_graduating_falls_due_the_next_day() {
    let mut sim = Sim::new();
    sim.piece("p", PieceStatus::Maintaining, 1, false);
    let seg = sim.pieces[0].segments[0];
    graduate_warm(&mut sim, seg, 1);
    // Graduated today: no cold review today.
    let today = Session::new(15.0, sim.now).next(&sim.learner());
    assert!(
        today.as_ref().is_none_or(|s| s.kind != Kind::ColdReview),
        "{today:?}"
    );
    sim.go_to_day(3);
    let step = next(&sim, &mut Session::new(15.0, sim.now)).unwrap();
    assert_eq!(step.kind, Kind::ColdReview);
    assert_eq!(step.base_id, seg);
    assert!(
        step.reason.contains("First review after graduating"),
        "{}",
        step.reason
    );
    assert!(step.cold && !step.metronome);
    // It is the opener, with no memory state to rank by.
    assert_eq!(step.phase, Phase::Opener);
}

#[test]
fn indirect_credit_lowers_priority_without_touching_fsrs() {
    let mut sim = Sim::new();
    let a = sim.piece("a", PieceStatus::Maintaining, 2, true);
    let b = sim.piece("b", PieceStatus::Maintaining, 2, false);
    let (sa, ca) = (sim.pieces[a].segments.clone(), sim.pieces[a].chain.unwrap());
    let sb = sim.pieces[b].segments.clone();
    // Both pieces' segments learnt the same day, cold.
    sim.go_to_day(1);
    for &s in sa.iter().chain(&sb) {
        sim.take(s, Some(Good), true, Guidance::None);
    }
    // Yesterday, a clean play of piece a as a whole (its own first cold
    // review, so it is not due itself today).
    sim.go_to_day(8);
    sim.take(ca, Some(Good), true, Guidance::None);
    sim.go_to_day(9);
    let l = sim.learner();
    // FSRS history is the same for both pieces' segments.
    let (ia, ib) = (l.item(sa[0]).unwrap(), l.item(sb[0]).unwrap());
    assert_eq!(ia.memory, ib.memory);
    assert_eq!(ia.last_review.map(|r| r.day), ib.last_review.map(|r| r.day));
    assert_eq!(ia.last_credit.unwrap().via, ca);

    let mut s = Session::new(30.0, sim.now);
    let mut order = Vec::new();
    while let Some(step) = s.next(&sim.learner()) {
        if step.kind == Kind::ColdReview {
            order.push((step.base_id, step.reason.clone()));
        }
        sim.play(&mut s, &step, Some(Good));
    }
    // Piece b's segments come first; piece a's say why they waited.
    let pos = |id: i64| order.iter().position(|(b, _)| *b == id).unwrap();
    assert!(
        pos(sb[0]).max(pos(sb[1])) < pos(sa[0]).min(pos(sa[1])),
        "{order:?}"
    );
    let (_, why) = &order[pos(sa[0])];
    assert!(why.contains("played in the whole piece yesterday"), "{why}");
}

#[test]
fn a_segment_and_its_chain_are_not_both_cold_reviewed() {
    let mut sim = Sim::new();
    let p = sim.piece("p", PieceStatus::Maintaining, 2, true);
    let (segs, chain) = (sim.pieces[p].segments.clone(), sim.pieces[p].chain.unwrap());
    sim.go_to_day(1);
    for &s in &segs {
        sim.take(s, Some(Good), true, Guidance::None);
    }
    sim.go_to_day(2);
    sim.take(chain, Some(Good), true, Guidance::None);
    sim.go_to_day(12);
    let l = sim.learner();
    for id in segs.iter().chain([&chain]) {
        assert!(l.item(*id).unwrap().retrievability(sim.now).unwrap() < tuning::REVIEW_BELOW_R);
    }
    let steps = sim.session(15.0, |_, _| Some(Good));
    let cold: Vec<i64> = steps.iter().filter(|s| s.cold).map(|s| s.base_id).collect();
    let chain_reviewed = cold.contains(&chain);
    let segs_reviewed = segs.iter().any(|s| cold.contains(s));
    assert!(chain_reviewed != segs_reviewed, "{cold:?}");
    // Every cold step really was the day's first play of its bars.
    for (_, step, take) in &sim.log {
        assert_eq!(step.cold, take.cold_review, "{step:?}");
    }
}

#[test]
fn cold_reviews_come_before_warming_up_their_bars() {
    let mut sim = Sim::new();
    let p = sim.piece("p", PieceStatus::Active, 3, true);
    let (segs, chain) = (sim.pieces[p].segments.clone(), sim.pieces[p].chain.unwrap());
    // The whole piece is learnt and has a memory state...
    sim.go_to_day(1);
    for &s in &segs {
        sim.take(s, Some(Good), true, Guidance::None);
    }
    sim.go_to_day(2);
    sim.take(chain, Some(Good), true, Guidance::None);
    sim.go_to_day(3);
    for &s in &segs {
        sim.take(s, Some(Good), true, Guidance::None);
    }
    // ... and everything is due again. One segment lapses (and is
    // repaired, warm): no cold step may follow a warm one on shared bars.
    sim.go_to_day(14);
    let l = sim.learner();
    assert!(l.item(chain).unwrap().retrievability(sim.now).unwrap() < tuning::REVIEW_BELOW_R);
    let mut s = Session::new(15.0, sim.now);
    let mut seen_warm = BTreeSet::new();
    while let Some(step) = s.next(&sim.learner()) {
        if step.cold {
            let bars = sim.learner().item(step.base_id).unwrap().bars;
            for w in &seen_warm {
                let wb = sim.learner().item(*w).unwrap().bars;
                assert!(!bars.overlaps(wb), "{step:?} after warming {w}");
            }
        } else {
            seen_warm.insert(step.base_id);
        }
        let rating = if step.base_id == segs[1] && step.cold {
            Again
        } else {
            Good
        };
        sim.play(&mut s, &step, Some(rating));
    }
}

#[test]
fn a_chain_review_comes_before_acquisition_on_its_bars() {
    let mut sim = Sim::new();
    let p = sim.piece("p", PieceStatus::Active, 2, true);
    let (segs, chain) = (sim.pieces[p].segments.clone(), sim.pieces[p].chain.unwrap());
    sim.go_to_day(1);
    for &s in &segs {
        sim.take(s, Some(Good), true, Guidance::None);
    }
    sim.go_to_day(2);
    sim.take(chain, Some(Good), true, Guidance::None);
    // A third segment is added to the piece (the chain keeps its memory and
    // stays unlocked) and put on the ladder.
    let new = 1000;
    let bars = learner::Bars::new(8, 11);
    sim.input.items.push(def(
        new,
        learner::ItemKind::Segment,
        None,
        Step::TOP,
        "p",
        bars,
    ));
    sim.input.items.push(def(
        new + 1,
        learner::ItemKind::Segment,
        Some(new),
        B80,
        "p",
        bars,
    ));
    for d in &mut sim.input.items {
        if d.id == chain {
            d.prerequisites.push(new);
            d.bars = learner::Bars::new(0, 11);
        }
    }
    sim.go_to_day(3);
    sim.take(new, Some(Hard), true, Guidance::None);
    sim.go_to_day(12);
    let l = sim.learner();
    assert_eq!(l.item(new).unwrap().regime, Regime::Acquisition);
    assert!(l.item(chain).unwrap().unlocked);
    // Make acquisition outrank every review: the segment has not been
    // played for days. Still, the chain's review comes first.
    let mut s = Session::new(15.0, sim.now);
    let mut steps = Vec::new();
    while let Some(step) = s.next(&sim.learner()) {
        sim.play(&mut s, &step, Some(Good));
        steps.push(step);
    }
    let first_warm = steps
        .iter()
        .position(|s| s.base_id == new && !s.cold)
        .unwrap();
    let chain_review = steps.iter().position(|s| s.base_id == chain && s.cold);
    let seg_reviews = steps.iter().any(|s| segs.contains(&s.base_id) && s.cold);
    // Either the chain was reviewed before the warm-up, or its segments
    // were picked for today instead (and the chain left for another day).
    match chain_review {
        Some(i) => assert!(i < first_warm, "{steps:?}"),
        None => assert!(seg_reviews, "{steps:?}"),
    }
}

#[test]
fn acquisition_blocks_rotate_after_four_takes() {
    let mut sim = Sim::new();
    sim.piece("a", PieceStatus::Active, 2, false);
    sim.piece("b", PieceStatus::Active, 2, false);
    let steps = sim.session(30.0, |_, s| {
        Some(if s.kind == Kind::Probe { Again } else { Hard })
    });
    let acq: Vec<PlanStep> = steps
        .into_iter()
        .filter(|s| s.kind == Kind::Acquisition)
        .collect();
    let runs = runs(&acq);
    assert!(
        runs.iter()
            .all(|&(_, n)| n <= tuning::MAX_BLOCK_TAKES as usize),
        "{runs:?}"
    );
    assert!(runs
        .iter()
        .any(|&(_, n)| n == tuning::MAX_BLOCK_TAKES as usize));
    // Consecutive blocks are on different segments.
    assert!(runs.windows(2).all(|w| w[0].0 != w[1].0), "{runs:?}");
}

#[test]
fn acquisition_blocks_rotate_after_a_step_gained() {
    let mut sim = Sim::new();
    sim.piece("a", PieceStatus::Active, 2, false);
    sim.piece("b", PieceStatus::Active, 2, false);
    let steps = sim.session(15.0, |_, s| {
        Some(if s.kind == Kind::Probe { Again } else { Good })
    });
    let acq: Vec<&PlanStep> = steps
        .iter()
        .filter(|s| s.kind == Kind::Acquisition)
        .collect();
    // Every take is Good: one take, one step, then the next item.
    for w in acq.windows(2) {
        assert_ne!(w[0].base_id, w[1].base_id, "{acq:?}");
    }
}

#[test]
fn acquisition_blocks_rotate_after_two_agains() {
    let mut sim = Sim::new();
    sim.piece("a", PieceStatus::Active, 2, false);
    sim.piece("b", PieceStatus::Active, 2, false);
    // Probes `Hard` start at both hands 80 %; then everything fails.
    let steps = sim.session(20.0, |_, s| {
        Some(if s.kind == Kind::Probe { Hard } else { Again })
    });
    let acq: Vec<PlanStep> = steps
        .iter()
        .filter(|s| s.kind == Kind::Acquisition)
        .cloned()
        .collect();
    let runs = runs(&acq);
    // The first block of each: B80 `Again`, B60 `Again`, then rotate.
    assert_eq!(runs[0].1, tuning::MAX_AGAINS_IN_ROW as usize, "{runs:?}");
    assert_eq!((acq[0].step, acq[1].step), (B80, B60));
    assert_ne!(acq[2].base_id, acq[0].base_id);
    assert!(
        runs.iter()
            .all(|&(_, n)| n <= tuning::MAX_BLOCK_TAKES as usize),
        "{runs:?}"
    );
    // An `Again` at 60 %: wait mode is suggested, and the metronome off.
    let wait: Vec<_> = steps.iter().filter(|s| s.wait_mode).collect();
    assert!(!wait.is_empty());
    assert!(wait
        .iter()
        .all(|s| !s.metronome && s.reason.contains("wait mode suggested")));
}

/// Consecutive takes of the same base item: (item, takes).
fn runs(steps: &[PlanStep]) -> Vec<(i64, usize)> {
    let mut out: Vec<(i64, usize)> = Vec::new();
    for s in steps {
        match out.last_mut() {
            Some((b, n)) if *b == s.base_id && s.kind == Kind::Acquisition => *n += 1,
            _ => out.push((s.base_id, 1)),
        }
    }
    out
}

#[test]
fn a_lapse_is_repaired_at_once() {
    let mut sim = Sim::new();
    let p = sim.piece("p", PieceStatus::Maintaining, 2, false);
    let segs = sim.pieces[p].segments.clone();
    learnt(&mut sim, segs[0], 1);
    learnt(&mut sim, segs[1], 1);
    sim.go_to_day(10);
    let mut s = Session::new(15.0, sim.now);
    let first = next(&sim, &mut s).unwrap();
    // Left-hand slips in the lapse.
    sim.play(&mut s, &first, Some(Again));
    let lapse = sim.input.takes.last_mut().unwrap();
    lapse.left_errors = 5;
    lapse.right_errors = 0;
    lapse.accuracy = Some(0.8);
    let repair = next(&sim, &mut s).unwrap();
    assert_eq!(repair.kind, Kind::Repair);
    assert_eq!(repair.base_id, first.base_id);
    // The failing hand at full tempo (`learner::Ladder::repair`).
    assert_eq!(repair.step, Step::new(Hands::Left, 100));
    assert_eq!(repair.reason, "Repair · left-hand slips");
    assert!(repair.metronome && !repair.cold);
    // Stepping down from it keeps to the failing hand.
    assert_eq!(
        s.step_down(&sim.learner()),
        Some(Step::new(Hands::Left, 80))
    );
}

#[test]
fn skipping_an_item_leaves_it_for_today() {
    let mut sim = Sim::new();
    sim.piece("a", PieceStatus::Active, 3, false);
    let mut s = Session::new(15.0, sim.now);
    let first = next(&sim, &mut s).unwrap();
    s.skip(&sim.learner(), first.item_id);
    let mut seen = Vec::new();
    while let Some(step) = s.next(&sim.learner()) {
        seen.push(step.base_id);
        sim.play(&mut s, &step, Some(Hard));
    }
    assert!(!seen.is_empty());
    assert!(!seen.contains(&first.base_id), "{seen:?}");
}

#[test]
fn the_player_can_step_down_up_or_pick_a_variant() {
    let mut sim = Sim::new();
    let p = sim.piece("a", PieceStatus::Active, 1, false);
    let seg = sim.pieces[p].segments[0];
    let mut s = Session::new(15.0, sim.now);
    let probe = next(&sim, &mut s).unwrap();
    assert_eq!(probe.kind, Kind::Probe);
    // Jump onto the ladder instead of the probe: the bottom.
    let l = sim.learner();
    let bottom = l.ladder(seg).unwrap().bottom();
    assert_eq!(s.step_up(&l), None, "nothing above a probe");
    assert_eq!(s.step_down(&l), Some(bottom));
    let step = next(&sim, &mut s).unwrap();
    assert_eq!(
        (step.kind, step.step, step.cold),
        (Kind::Acquisition, bottom, false)
    );
    assert_eq!(step.item_id, l.variant(seg, bottom).unwrap());
    assert!(step.reason.ends_with("(chosen)"), "{}", step.reason);
    assert!(step.metronome);
    sim.play(&mut s, &step, Some(Hard));
    // Pick a variant, then step up from it.
    let l = sim.learner();
    assert_eq!(s.choose_step(&l, LH80), Some(LH80));
    let step = next(&sim, &mut s).unwrap();
    assert_eq!(step.item_id, l.variant(seg, LH80).unwrap());
    assert_eq!(s.step_up(&l), Some(B60));
    assert_eq!(next(&sim, &mut s).unwrap().step, B60);
    assert_eq!(s.step_down(&l), Some(LH80));
    // A step the segment does not have is refused.
    assert_eq!(s.choose_step(&l, Step::new(Hands::Both, 70)), None);
}

#[test]
fn archiving_or_a_tempo_change_replans() {
    let mut sim = Sim::new();
    sim.piece("a", PieceStatus::Active, 3, false);
    let mut s = Session::new(15.0, sim.now);
    let first = next(&sim, &mut s).unwrap();
    sim.play(&mut s, &first, Some(Hard));
    let block = next(&sim, &mut s).unwrap();
    assert_eq!(
        (block.kind, block.base_id),
        (Kind::Acquisition, first.base_id)
    );
    // Archived mid-block: the next step is about something else.
    sim.archive(first.base_id);
    let after = next(&sim, &mut s).unwrap();
    assert_ne!(after.base_id, first.base_id);
    // After a tempo change, a replan picks afresh from the same state.
    s.replan();
    assert_eq!(next(&sim, &mut s).map(|s| s.base_id), Some(after.base_id));
}

#[test]
fn a_take_off_the_plan_is_taken_into_account() {
    let mut sim = Sim::new();
    let p = sim.piece("a", PieceStatus::Active, 2, false);
    let other = sim.pieces[p].segments[1];
    let mut s = Session::new(15.0, sim.now);
    let offered = next(&sim, &mut s).unwrap();
    assert_ne!(offered.base_id, other);
    // The player plays something else instead (Free play in the session).
    sim.take(other, Some(Hard), false, Guidance::None);
    s.record(
        &sim.learner(),
        Played {
            item_id: other,
            rating: Some(Hard),
            cold_review: false,
        },
    );
    let step = next(&sim, &mut s).unwrap();
    // The block offered is dropped; the other segment is not offered again
    // straight away.
    assert_ne!(step.base_id, other);
}

#[test]
fn the_session_closes_with_a_play_through() {
    let mut sim = Sim::new();
    let p = sim.piece("p", PieceStatus::Active, 2, true);
    let (segs, chain) = (sim.pieces[p].segments.clone(), sim.pieces[p].chain.unwrap());
    sim.piece("q", PieceStatus::Active, 6, false);
    for &s in &segs {
        learnt(&mut sim, s, 1);
    }
    sim.go_to_day(2);
    let steps = sim.session(10.0, player());
    let last = steps.last().unwrap();
    assert_eq!(
        (last.phase, last.kind, last.base_id),
        (Phase::Closer, Kind::PlayThrough, chain)
    );
    assert_eq!(last.reason, "Play-through · whole piece");
    assert!(!last.cold && !last.metronome);
    assert_eq!(steps.iter().filter(|s| s.phase == Phase::Closer).count(), 1);
    // Saved as a warm take: its bars are exposed, not reviewed.
    let (_, _, take) = sim.log.last().unwrap();
    assert!(!take.cold_review);
    // The time was used.
    assert!(
        (sim.now - morning(2)).num_seconds() as f64 >= 10.0 * 60.0 - tuning::CLOSER_WINDOW_SECS
    );
}

#[test]
fn a_session_ends_within_its_budget() {
    for minutes in [5.0, 10.0, 20.0, 30.0] {
        let mut sim = Sim::new();
        sim.piece("a", PieceStatus::Active, 6, true);
        sim.piece("b", PieceStatus::Active, 6, true);
        let start = sim.now;
        sim.session(minutes, player());
        let spent = (sim.now - start).num_seconds() as f64;
        assert!(spent <= minutes * 60.0 + 60.0, "{minutes} min: {spent} s");
        assert!(spent >= minutes * 60.0 * 0.7, "{minutes} min: {spent} s");
    }
}

#[test]
fn steps_serialize_for_the_cli_and_the_desktop() {
    let mut sim = Sim::new();
    sim.piece("a", PieceStatus::Active, 2, false);
    let mut s = Session::new(15.0, sim.now);
    let step = next(&sim, &mut s).unwrap();
    let json = serde_json::to_value(&step).unwrap();
    assert_eq!(json["kind"], "probe");
    assert_eq!(json["phase"], "core");
    assert_eq!(json["step"]["hands"], "both");
    // A session can be saved and resumed.
    let saved = serde_json::to_string(&s).unwrap();
    let mut resumed: Session = serde_json::from_str(&saved).unwrap();
    assert_eq!(resumed.next(&sim.learner()), Some(step));
}

#[test]
fn a_preview_never_offers_the_same_cold_pass_twice() {
    // `piano plan`: record each step as if played, without a take in the
    // log, and move the clock on by its estimate.
    let mut sim = Sim::new();
    let p = sim.piece("p", PieceStatus::Active, 3, true);
    for &s in &sim.pieces[p].segments.clone() {
        learnt(&mut sim, s, 1);
    }
    sim.piece("q", PieceStatus::Active, 4, false);
    sim.go_to_day(9);
    let mut s = Session::new(15.0, sim.now);
    let mut cold = BTreeSet::new();
    let mut steps = 0;
    loop {
        let l = learner::rebuild(&sim.input, sim.at());
        let Some(step) = s.next(&l) else { break };
        if step.cold {
            assert!(cold.insert(step.base_id), "{step:?} offered cold twice");
        }
        s.record(
            &l,
            Played {
                item_id: step.item_id,
                rating: Some(Good),
                cold_review: step.cold,
            },
        );
        sim.now += chrono::Duration::milliseconds((step.take_secs * 1000.0) as i64);
        steps += 1;
        assert!(steps < 200, "the preview never ended");
    }
    assert!(!cold.is_empty());
    assert!(s.ended().is_some());
}

#[test]
fn a_session_across_4_am_keeps_its_day() {
    let mut sim = Sim::new();
    sim.piece("a", PieceStatus::Active, 6, true);
    sim.piece("b", PieceStatus::Active, 6, true);
    // Yesterday's session took both segments to the top; today's (late at
    // night) graduates them warm.
    sim.session(15.0, player());
    sim.now = day(1).and_hms_opt(3, 40, 0).unwrap().and_utc() + chrono::Duration::days(1);
    assert_eq!(sim.at().today, day(1));
    let start = sim.log.len();
    let steps = sim.session(40.0, player());
    assert!(sim.at().today == day(2), "the session crossed 4 a.m.");
    // Nothing played in the session is offered cold later in it.
    let mut seen = BTreeSet::new();
    for (_, step, take) in &sim.log[start..] {
        if step.cold {
            assert!(
                !seen.contains(&step.base_id),
                "{step:?} after warm practice"
            );
        }
        assert!(!(take.cold_review && seen.contains(&step.base_id)));
        seen.insert(step.base_id);
    }
    // The caps hold for the session's day.
    let probes = steps.iter().filter(|s| s.kind == Kind::Probe).count();
    let acquired_day1 = sim
        .learner()
        .items()
        .filter(|i| i.acquired_on == Some(day(1)))
        .count();
    assert!(
        acquired_day1 <= tuning::NEW_PER_DAY,
        "{acquired_day1} entered acquisition on day 1"
    );
    assert_eq!(
        probes, 0,
        "the day's new segments were started yesterday evening"
    );
}

#[test]
fn replanning_mid_block_keeps_the_segment() {
    let mut sim = Sim::new();
    sim.piece("a", PieceStatus::Active, 3, false);
    sim.piece("b", PieceStatus::Active, 3, false);
    let mut s = Session::new(15.0, sim.now);
    let first = loop {
        let step = next(&sim, &mut s).unwrap();
        if step.kind == Kind::Acquisition {
            break step;
        }
        sim.play(&mut s, &step, Some(Again));
    };
    sim.play(&mut s, &first, Some(Hard));
    // The target tempo changes inline: the block goes on.
    s.replan();
    let after = next(&sim, &mut s).unwrap();
    assert_eq!(
        (after.kind, after.base_id),
        (Kind::Acquisition, first.base_id)
    );
    // A step offered but not played is dropped by a replan, and chosen
    // afresh (the same, here).
    s.skip(&sim.learner(), first.base_id);
    let other = next(&sim, &mut s).unwrap();
    s.replan();
    assert_eq!(next(&sim, &mut s).unwrap().base_id, other.base_id);
}

#[test]
fn skips_carry_into_the_days_next_session() {
    let mut sim = Sim::new();
    sim.piece("a", PieceStatus::Active, 3, false);
    let mut s = Session::new(15.0, sim.now);
    let first = next(&sim, &mut s).unwrap();
    s.skip(&sim.learner(), first.item_id);
    let mut later = Session::new(15.0, sim.now).with_skipped(s.skipped().iter().copied());
    assert_ne!(next(&sim, &mut later).unwrap().base_id, first.base_id);
}

#[test]
fn a_session_says_why_it_ended() {
    let mut sim = Sim::new();
    let mut s = Session::new(15.0, sim.now);
    assert_eq!(next(&sim, &mut s), None);
    assert_eq!(s.ended(), Some(planner::End::NothingToOffer));

    sim.piece("a", PieceStatus::Active, 6, false);
    let mut s = Session::new(5.0, sim.now);
    while let Some(step) = s.next(&sim.learner()) {
        sim.play(&mut s, &step, Some(Hard));
    }
    assert_eq!(s.ended(), Some(planner::End::BudgetSpent));

    // With a graduated whole piece, the closer ends it.
    let mut sim = Sim::new();
    let p = sim.piece("p", PieceStatus::Active, 2, true);
    for &seg in &sim.pieces[p].segments.clone() {
        learnt(&mut sim, seg, 1);
    }
    sim.piece("q", PieceStatus::Active, 6, false);
    sim.go_to_day(2);
    let mut s = Session::new(10.0, sim.now);
    let mut grade = player();
    while let Some(step) = s.next(&sim.learner()) {
        let r = grade(&sim.learner(), &step);
        sim.play(&mut s, &step, r);
    }
    assert_eq!(s.ended(), Some(planner::End::Closed));
}

#[test]
fn a_long_whole_piece_still_closes_the_session() {
    let mut sim = Sim::new();
    // 12 segments of 4 measures: the whole piece is ~3.4 minutes, longer
    // than the closing window.
    let p = sim.piece("p", PieceStatus::Active, 12, true);
    for &seg in &sim.pieces[p].segments.clone() {
        learnt(&mut sim, seg, 1);
    }
    let chain = sim.pieces[p].chain.unwrap();
    sim.take(chain, Some(Good), true, Guidance::None);
    sim.piece("q", PieceStatus::Active, 8, false);
    // Nothing of the piece is due today.
    sim.go_to_day(2);
    let l = sim.learner();
    let secs = l.item(chain).unwrap().take_secs.unwrap();
    assert!(secs > tuning::CLOSER_WINDOW_SECS);
    let steps = sim.session(15.0, player());
    let last = steps.last().unwrap();
    assert_eq!((last.kind, last.base_id), (Kind::PlayThrough, chain));
}

/// Run a session to its end; returns it.
fn run_dry(sim: &mut Sim, minutes: f64) -> Session {
    let mut s = Session::new(minutes, sim.now);
    let mut grade = player();
    while let Some(step) = s.next(&sim.learner()) {
        let r = grade(&sim.learner(), &step);
        sim.play(&mut s, &step, r);
    }
    s
}

#[test]
fn a_small_library_offers_extras_once_it_runs_dry() {
    let mut sim = Sim::new();
    let p = sim.piece("p", PieceStatus::Active, 2, true);
    for &seg in &sim.pieces[p].segments.clone() {
        learnt(&mut sim, seg, 1);
    }
    let chain = sim.pieces[p].chain.unwrap();
    sim.take(chain, Some(Good), true, Guidance::None);
    // The next day nothing is due and nothing is left to learn.
    sim.go_to_day(2);
    let mut s = run_dry(&mut sim, 15.0);
    assert_eq!(s.ended(), Some(planner::End::NothingToOffer));
    assert!(s.remaining_secs(sim.now) > 60.0);
    let l = sim.learner();
    let extras = s.extras(&l);
    assert!(!extras.is_empty());
    assert!(extras
        .iter()
        .all(|e| e.phase == Phase::Extra && e.reason.starts_with("Extra · ")));
    assert!(
        extras.iter().all(|e| e.kind != Kind::ColdReview),
        "{extras:?}"
    );
    let play = extras.iter().find(|e| e.kind == Kind::PlayThrough).unwrap();
    // Picked, it runs through the normal flow, and the session ends again.
    let step = s.pick(&l, play).unwrap();
    assert_eq!(next(&sim, &mut s), Some(step.clone()));
    sim.play(&mut s, &step, Some(Good));
    assert_eq!(next(&sim, &mut s), None);
    assert_eq!(s.ended(), Some(planner::End::NothingToOffer));
    // Nothing is picked for the player.
    assert_eq!(next(&sim, &mut s), None);
}

#[test]
fn extras_are_only_offered_once_the_session_runs_dry() {
    let mut sim = Sim::new();
    sim.piece("p", PieceStatus::Active, 4, false);
    let mut s = Session::new(15.0, sim.now);
    let first = next(&sim, &mut s).unwrap();
    assert!(s.extras(&sim.learner()).is_empty());
    assert!(s.pick(&sim.learner(), &first).is_none());
}

#[test]
fn extras_never_include_cold_reviews() {
    let mut sim = Sim::new();
    let m = sim.piece("m", PieceStatus::Maintaining, 3, true);
    for &seg in &sim.pieces[m].segments.clone() {
        learnt(&mut sim, seg, 1);
    }
    // Reviewed the day before: well known, not due, so nothing to review.
    sim.go_to_day(2);
    let s = run_dry(&mut sim, 15.0);
    assert_eq!(s.ended(), Some(planner::End::NothingToOffer));
    let extras = s.extras(&sim.learner());
    assert!(
        extras.iter().all(|e| !e.cold || e.kind == Kind::Probe),
        "{extras:?}"
    );
    assert!(extras.iter().all(|e| e.kind != Kind::ColdReview));
}

#[test]
fn the_new_segment_extra_is_next_in_score_order() {
    let mut sim = Sim::new();
    let p = sim.piece("p", PieceStatus::Active, 5, false);
    let segs = sim.pieces[p].segments.clone();
    // Today's two new segments entered acquisition and were skipped for
    // today, so the session runs dry while unseen segments remain.
    sim.take(segs[0], Some(Hard), true, Guidance::None);
    sim.take(segs[1], Some(Hard), true, Guidance::None);
    let mut s = Session::new(15.0, sim.now).with_skipped([segs[0], segs[1]]);
    assert_eq!(next(&sim, &mut s), None);
    assert_eq!(s.ended(), Some(planner::End::NothingToOffer));
    let l = sim.learner();
    let extras = s.extras(&l);
    let new: Vec<_> = extras.iter().filter(|e| e.kind == Kind::Probe).collect();
    assert_eq!(new.len(), 1, "{extras:?}");
    assert_eq!(new[0].base_id, segs[2]);
    assert_eq!(new[0].reason, "Extra · New segment · cold probe");
    // Picked and played, the segment is on the ladder. Nothing starts on
    // its own: warm practice on it is the next extra on offer.
    let step = s.pick(&l, new[0]).unwrap();
    sim.play(&mut s, &step, Some(Hard));
    assert_eq!(next(&sim, &mut s), None);
    let extras = s.extras(&sim.learner());
    let more = extras.iter().find(|e| e.kind == Kind::Acquisition).unwrap();
    assert_eq!(more.base_id, segs[2]);
    assert!(!more.cold);
    // And the next new segment beyond the caps is the one after.
    let new: Vec<_> = extras.iter().filter(|e| e.kind == Kind::Probe).collect();
    assert_eq!(new[0].base_id, segs[3]);
}

#[test]
fn a_play_through_too_long_for_the_time_left_does_not_crowd_out_what_fits() {
    let mut sim = Sim::new();
    // A whole piece of about three and a half minutes, already learnt (a
    // clean run in Free play), and nothing else of it to close with.
    let p = sim.piece("p", PieceStatus::Active, 12, true);
    let chain = sim.pieces[p].chain.unwrap();
    sim.take(chain, Some(Good), true, Guidance::None);
    assert!(sim.learner().item(chain).unwrap().unlocked);
    sim.piece("q", PieceStatus::Active, 2, false);
    sim.go_to_day(2);
    let start = sim.now;
    let mut s = Session::new(15.0, start);
    // A take ran long: two minutes are left, too few for the whole piece
    // but enough for a probe.
    sim.now = start + chrono::Duration::seconds(13 * 60);
    let step = next(&sim, &mut s).expect("a probe still fits");
    assert_eq!(step.kind, Kind::Probe);
}

#[test]
fn the_passes_of_a_repeat_are_the_same_bars() {
    let mut sim = Sim::new();
    // Two segments, the first and second pass of a repeated four bars:
    // different unfolded bars, the same written ones.
    let p = sim.piece("p", PieceStatus::Maintaining, 2, false);
    let segs = sim.pieces[p].segments.clone();
    for d in sim.input.items.iter_mut() {
        d.written = vec![0, 1, 2, 3];
    }
    learnt(&mut sim, segs[0], 1);
    learnt(&mut sim, segs[1], 1);
    sim.go_to_day(10);
    let mut s = Session::new(15.0, sim.now);
    let first = next(&sim, &mut s).unwrap();
    assert_eq!(first.kind, Kind::ColdReview);
    sim.play(&mut s, &first, Some(Good));
    // The other pass is warm now: not offered as a cold review.
    while let Some(step) = next(&sim, &mut s) {
        assert!(
            !(step.cold && step.base_id != first.base_id),
            "{step:?} after {first:?}"
        );
        sim.play(&mut s, &step, Some(Good));
    }
}

/// The kinds of what the session counts as done, as it saves them.
fn done_kinds(s: &Session) -> Vec<serde_json::Value> {
    serde_json::to_value(s).unwrap()["done"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["kind"].clone())
        .collect()
}

#[test]
fn a_take_off_the_plan_counts_as_what_it_was_not_what_it_led_to() {
    let kind = |k: Kind| serde_json::to_value(k).unwrap();
    // A clean probe graduates its segment, but was a probe.
    let mut sim = Sim::new();
    let p = sim.piece("a", PieceStatus::Active, 2, false);
    let other = sim.pieces[p].segments[1];
    let mut s = Session::new(15.0, sim.now);
    let offered = next(&sim, &mut s).unwrap();
    assert_ne!(offered.base_id, other);
    let t = sim.take(other, Some(Good), true, Guidance::None);
    assert!(t.cold_review && sim.learner().item(other).unwrap().graduated());
    s.record(
        &sim.learner(),
        Played {
            item_id: other,
            rating: Some(Good),
            cold_review: true,
        },
    );
    assert_eq!(done_kinds(&s), [kind(Kind::Probe)]);

    // A take abandoned before a note was played was no take of it: the
    // probe after it is still the probe.
    let mut sim = Sim::new();
    let p = sim.piece("a", PieceStatus::Active, 2, false);
    let other = sim.pieces[p].segments[1];
    let mut s = Session::new(15.0, sim.now);
    let offered = next(&sim, &mut s).unwrap();
    assert_ne!(offered.base_id, other);
    sim.take(other, None, false, Guidance::None);
    let empty = sim.input.takes.last_mut().unwrap();
    (empty.played, empty.reached_end, empty.credit) = (false, false, Vec::new());
    let t = sim.take(other, Some(Good), true, Guidance::None);
    assert!(t.cold_review);
    s.record(
        &sim.learner(),
        Played {
            item_id: other,
            rating: Some(Good),
            cold_review: true,
        },
    );
    assert_eq!(done_kinds(&s), [kind(Kind::Probe)]);

    // A lapsed cold review starts a repair, but was a cold review.
    let mut sim = Sim::new();
    let p = sim.piece("p", PieceStatus::Maintaining, 2, false);
    let segs = sim.pieces[p].segments.clone();
    learnt(&mut sim, segs[0], 1);
    learnt(&mut sim, segs[1], 1);
    sim.go_to_day(10);
    let mut s = Session::new(15.0, sim.now);
    let offered = next(&sim, &mut s).unwrap();
    let other = *segs.iter().find(|&&b| b != offered.base_id).unwrap();
    let t = sim.take(other, Some(Again), true, Guidance::None);
    assert!(t.cold_review && sim.learner().item(other).unwrap().repair.is_some());
    s.record(
        &sim.learner(),
        Played {
            item_id: other,
            rating: Some(Again),
            cold_review: true,
        },
    );
    assert_eq!(done_kinds(&s), [kind(Kind::ColdReview)]);
}

#[test]
fn a_session_that_ran_dry_looks_again_after_a_replan() {
    let mut sim = Sim::new();
    sim.piece("p", PieceStatus::Paused, 2, false);
    let mut s = Session::new(15.0, sim.now);
    assert_eq!(next(&sim, &mut s), None);
    assert_eq!(s.ended(), Some(planner::End::NothingToOffer));
    // The piece is made Active from the session.
    sim.status(0, PieceStatus::Active);
    s.replan();
    assert_eq!(next(&sim, &mut s).unwrap().kind, Kind::Probe);
}

#[test]
fn clean_cold_probes_do_not_burn_daily_cap_and_exhaust_easy_piece() {
    let mut sim = Sim::new();
    let easy = sim.piece("easy", PieceStatus::Active, 4, false);
    let hard = sim.piece("hard", PieceStatus::Active, 4, false);
    let easy_segs = sim.pieces[easy].segments.clone();
    let hard_segs = sim.pieces[hard].segments.clone();

    // Every segment of `easy` passes on the first cold probe (`Good`);
    // `hard`'s probes are `Hard` (entering acquisition).
    let steps = sim.session(30.0, |_, s| {
        if s.kind == Kind::Probe && s.piece == "easy" {
            Some(Good)
        } else {
            Some(Hard)
        }
    });
    let probes: Vec<i64> = steps
        .iter()
        .filter(|s| s.kind == Kind::Probe)
        .map(|s| s.base_id)
        .collect();
    // All 4 segments of `easy` probed first in score order, then NEW_PER_DAY
    // segments of `hard` entered acquisition.
    let mut expected = easy_segs.clone();
    expected.extend(&hard_segs[..tuning::NEW_PER_DAY]);
    assert_eq!(probes, expected);
    let l = sim.learner();
    for &seg in &easy_segs {
        assert!(l.item(seg).unwrap().graduated());
        assert_eq!(l.item(seg).unwrap().acquired_on, None);
    }
    for &seg in &hard_segs[..tuning::NEW_PER_DAY] {
        assert_eq!(l.item(seg).unwrap().regime, Regime::Acquisition);
        assert_eq!(l.item(seg).unwrap().acquired_on, Some(day(1)));
    }
}

#[test]
fn new_piece_waits_until_open_piece_is_exhausted_for_today() {
    let mut sim = Sim::new();
    let a = sim.piece("a", PieceStatus::Active, 2, false);
    let b = sim.piece("b", PieceStatus::Active, 2, false);
    let sa = sim.pieces[a].segments.clone();
    let sb = sim.pieces[b].segments.clone();

    // Piece a: seg 0 passed cold probe; seg 1 is in acquisition and NOT yet
    // clean today. Piece a has no unseen segments left, but still has
    // unfinished acquisition work today, so piece b must not open yet.
    learnt(&mut sim, sa[0], 1);
    sim.take(sa[1], Some(Hard), true, Guidance::None);
    let mut s = Session::new(15.0, sim.now);
    let step = next(&sim, &mut s).unwrap();
    assert_eq!(step.piece, "a");
    assert_eq!(step.kind, Kind::Acquisition);

    // Even if we finish several blocks on sa[1] without getting it clean
    // today, piece b stays closed.
    let steps = sim.session(10.0, |_, _| Some(Hard));
    assert!(
        steps.iter().all(|s| s.piece == "a"),
        "b should not open while a still has unfinished acquisition today: {steps:?}"
    );

    // Once sa[1] gets its clean take today (1 of 2 clean days), piece a has
    // no unseen segments and no unfinished acquisition left for today: b opens.
    sim.take(sa[1], Some(Good), false, Guidance::None);
    let mut s = Session::new(15.0, sim.now);
    let step = next(&sim, &mut s).unwrap();
    assert_eq!((step.kind, step.base_id), (Kind::Probe, sb[0]));
}

#[test]
fn brand_new_pieces_open_in_library_order() {
    let mut sim = Sim::new();
    // Reverse alphabetical names: library order must beat name/hash order.
    let first = sim.piece("z-first", PieceStatus::Active, 2, false);
    sim.piece("m-second", PieceStatus::Active, 2, false);
    sim.piece("a-third", PieceStatus::Active, 2, false);
    let mut s = Session::new(15.0, sim.now);
    let step = next(&sim, &mut s).unwrap();
    assert_eq!(step.kind, Kind::Probe);
    assert_eq!(step.base_id, sim.pieces[first].segments[0]);
}

#[test]
fn multiple_already_open_pieces_finish_closest_first() {
    let mut sim = Sim::new();
    let long = sim.piece("long", PieceStatus::Active, 5, false);
    let almost = sim.piece("almost", PieceStatus::Active, 2, false);
    let untouched = sim.piece("untouched", PieceStatus::Active, 2, false);

    // Both `long` (4 unseen left) and `almost` (1 unseen left) were already
    // started; `untouched` was not.
    let long_seg = sim.pieces[long].segments[0];
    let almost_seg = sim.pieces[almost].segments[0];
    learnt(&mut sim, long_seg, 1);
    learnt(&mut sim, almost_seg, 1);
    sim.go_to_day(2);

    let mut s = Session::new(15.0, sim.now);
    let step = next(&sim, &mut s).unwrap();
    // `almost` has fewer unseen segments left, so it finishes before `long`,
    // and `untouched` is not opened.
    assert_eq!(step.kind, Kind::Probe);
    assert_eq!(step.base_id, sim.pieces[almost].segments[1]);
    assert_ne!(step.piece, sim.pieces[untouched].name);
}

#[test]
fn failing_probe_gets_a_ladder_block_before_probing_next_segment() {
    let mut sim = Sim::new();
    let p = sim.piece("a", PieceStatus::Active, 4, false);
    let segs = sim.pieces[p].segments.clone();
    let mut s = Session::new(15.0, sim.now);
    let first = next(&sim, &mut s).unwrap();
    assert_eq!((first.kind, first.base_id), (Kind::Probe, segs[0]));
    // Bomb the probe (Again -> enters ladder at 60%).
    sim.play(&mut s, &first, Some(Again));
    let second = next(&sim, &mut s).unwrap();
    assert_eq!(
        (second.kind, second.base_id),
        (Kind::Acquisition, segs[0]),
        "work on the segment that just failed its probe before probing the next one"
    );
}
