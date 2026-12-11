//! The milestone 2 gate: a week of daily practice without fighting the
//! schedule. A player practises 15 minutes a day, playing what the planner
//! offers, on two Active pieces, a Maintaining one and a Paused one.

mod common;

use common::*;
use eval::Rating;
use learner::{ItemKind, Regime};
use planner::{tuning, Kind, Phase};
use std::collections::{BTreeMap, BTreeSet};
use store::{Guidance, PieceStatus};

const MINUTES: f64 = 15.0;

/// The library, with the Maintaining piece learnt in November.
fn library() -> Sim {
    let mut sim = Sim::new();
    sim.piece("active-a", PieceStatus::Active, 10, true);
    sim.piece("active-b", PieceStatus::Active, 8, true);
    let kept = sim.piece("kept", PieceStatus::Maintaining, 3, true);
    sim.piece("paused", PieceStatus::Paused, 4, true);
    // Learnt in November: clean cold reviews of each segment, then of the
    // whole piece.
    let p = &sim.pieces[kept];
    let (segments, chain) = (p.segments.clone(), p.chain.unwrap());
    for (n, d) in [-12, -7].into_iter().enumerate() {
        sim.go_to_day(d);
        for &s in &segments {
            sim.take(s, Some(Rating::Good), true, Guidance::None);
        }
        if n == 1 {
            sim.go_to_day(d + 3);
            sim.take(chain, Some(Rating::Good), true, Guidance::None);
        }
    }
    sim
}

#[test]
fn a_week_of_daily_practice() {
    let mut sim = library();
    let mut grade = player();
    let mut by_day = Vec::new();
    for d in 1..=7 {
        sim.go_to_day(d);
        let start = sim.now;
        let steps = sim.session(MINUTES, &mut grade);
        let spent = (sim.now - start).num_seconds() as f64;
        by_day.push((d, steps, spent));
    }
    let l = sim.learner();
    let names: Vec<String> = sim.pieces.iter().map(|p| p.name.clone()).collect();

    for (d, steps, spent) in &by_day {
        let summary: Vec<String> = steps
            .iter()
            .map(|s| format!("{:?}/{} {}", s.kind, s.base_id, s.reason))
            .collect();
        eprintln!(
            "day {d}: {:.1} min\n  {}",
            spent / 60.0,
            summary.join("\n  ")
        );

        // The budget is filled, and not overrun by more than a take.
        assert!(
            *spent <= MINUTES * 60.0 + 60.0,
            "day {d} ran over: {spent} s"
        );
        assert!(
            *spent >= MINUTES * 60.0 * 0.75,
            "day {d} left time unused: {spent} s"
        );
        assert!(steps.iter().all(|s| !s.reason.is_empty()));

        // Only Active and Maintaining pieces; Maintaining only reviewed.
        for s in steps {
            let piece = &names[sim.piece_of(s.base_id)];
            assert_ne!(piece, "paused", "day {d}: {s:?}");
            if piece == "kept" {
                assert!(
                    matches!(s.kind, Kind::ColdReview | Kind::Repair | Kind::PlayThrough),
                    "day {d}: a Maintaining piece got {s:?}"
                );
            }
            // The metronome: off for cold passes and the play-through; on
            // below full tempo or with one hand, unless in wait mode.
            if s.cold || s.kind == Kind::PlayThrough {
                assert!(!s.metronome);
            } else if !s.wait_mode
                && (s.step.tempo_percent < 100 || s.step.hands != score::Hands::Both)
            {
                assert!(s.metronome, "{s:?}");
            }
        }
    }

    // Cold reviews: never twice in a day, never a segment and its chain on
    // the same day.
    let mut cold_by_day: BTreeMap<_, Vec<i64>> = BTreeMap::new();
    for (day, step, take) in &sim.log {
        if take.cold_review {
            cold_by_day.entry(*day).or_default().push(step.base_id);
        }
        // A step offered as a cold pass was a cold review.
        if step.cold {
            assert!(take.cold_review, "{step:?} was not cold");
        }
    }
    for (day, items) in &cold_by_day {
        let unique: BTreeSet<_> = items.iter().collect();
        assert_eq!(
            unique.len(),
            items.len(),
            "{day}: reviewed twice: {items:?}"
        );
        for p in &sim.pieces {
            if let Some(c) = p.chain {
                let segs = p.segments.iter().any(|s| items.contains(s));
                assert!(
                    !(segs && items.contains(&c)),
                    "{day}: segment and chain of {}",
                    p.name
                );
            }
        }
    }

    // New material: capped per piece and per day, in score order.
    let mut started: BTreeMap<_, Vec<i64>> = BTreeMap::new();
    for item in l.items().filter(|i| i.kind == ItemKind::Segment) {
        if let Some(d) = item.started_on {
            started.entry(d).or_default().push(item.id);
        }
    }
    for p in &sim.pieces {
        let order: Vec<i64> = p
            .segments
            .iter()
            .copied()
            .filter(|&s| l.item(s).unwrap().started_on.is_some())
            .collect();
        let n = order.len();
        assert_eq!(
            order,
            p.segments[..n].to_vec(),
            "{}: not started in score order",
            p.name
        );
    }
    for (d, items) in &started {
        if *d < day(1) {
            continue;
        }
        assert!(items.len() <= tuning::NEW_PER_DAY, "{d}: {items:?}");
        for p in &sim.pieces {
            let here = items.iter().filter(|i| p.segments.contains(i)).count();
            assert!(
                here <= tuning::NEW_PER_PIECE_PER_DAY,
                "{d}: {} started {here}",
                p.name
            );
        }
    }
    let acquiring = l
        .items()
        .filter(|i| i.regime == Regime::Acquisition)
        .count();
    assert!(acquiring <= tuning::MAX_ACQUIRING);

    // No piece starves: each Active piece is practised at least 5 days out
    // of 7, and the Maintaining piece is reviewed during the week.
    for (i, p) in sim.pieces.iter().enumerate() {
        let days: BTreeSet<_> = by_day
            .iter()
            .filter(|(_, steps, _)| steps.iter().any(|s| sim.piece_of(s.base_id) == i))
            .map(|(d, _, _)| *d)
            .collect();
        match p.name.as_str() {
            "active-a" | "active-b" => assert!(days.len() >= 5, "{} on {days:?}", p.name),
            "kept" => assert!(!days.is_empty(), "the Maintaining piece was never reviewed"),
            _ => assert!(days.is_empty()),
        }
    }

    // Progress: segments graduate, and are reviewed again after.
    let graduated = sim.pieces[..2]
        .iter()
        .flat_map(|p| &p.segments)
        .filter(|&&s| l.item(s).unwrap().graduated())
        .count();
    assert!(graduated >= 3, "only {graduated} segments graduated");
    let first_reviews = sim
        .log
        .iter()
        .filter(|(_, s, _)| s.reason.contains("First review after graduating"))
        .count();
    assert!(first_reviews >= 1);

    // Once segments have graduated (day 3), there is a review to open with.
    for (d, steps, _) in &by_day[2..] {
        assert_eq!(steps[0].phase, Phase::Opener, "day {d}");
        assert_eq!(steps[0].kind, Kind::ColdReview);
    }
}

#[test]
fn a_week_replays_the_same_way() {
    let run = || {
        let mut sim = library();
        let mut grade = player();
        let mut all = Vec::new();
        for d in 1..=4 {
            sim.go_to_day(d);
            all.extend(sim.session(MINUTES, &mut grade));
        }
        all
    };
    assert_eq!(run(), run());
}

/// Daily sessions of `minutes` on days `1..=days`; per day, the steps and
/// the seconds spent.
fn run(sim: &mut Sim, days: i64, minutes: f64) -> Vec<(Vec<planner::PlanStep>, f64)> {
    let mut grade = player();
    (1..=days)
        .map(|d| {
            sim.go_to_day(d);
            let start = sim.now;
            let steps = sim.session(minutes, &mut grade);
            (steps, (sim.now - start).num_seconds() as f64)
        })
        .collect()
}

#[test]
fn three_active_pieces_each_get_their_turn() {
    let mut sim = Sim::new();
    for name in ["a", "b", "c"] {
        sim.piece(name, PieceStatus::Active, 8, true);
    }
    let days = run(&mut sim, 7, MINUTES);
    for (i, p) in sim.pieces.iter().enumerate() {
        let practised: Vec<usize> = days
            .iter()
            .enumerate()
            .filter(|(_, (steps, _))| steps.iter().any(|s| sim.piece_of(s.base_id) == i))
            .map(|(d, _)| d + 1)
            .collect();
        assert!(
            practised.len() >= 5,
            "{} practised on days {practised:?}",
            p.name
        );
        assert!(
            practised[0] <= 2,
            "{} first practised on day {}",
            p.name,
            practised[0]
        );
    }
}

#[test]
fn an_unlocked_whole_piece_is_reviewed_soon() {
    let mut sim = Sim::new();
    sim.piece("a", PieceStatus::Active, 10, true);
    sim.piece("b", PieceStatus::Active, 10, true);
    let mut grade = player();
    let mut unlocked: BTreeMap<i64, i64> = BTreeMap::new();
    for d in 1..=21 {
        sim.go_to_day(d);
        let l = sim.learner();
        for p in &sim.pieces {
            let chain = p.chain.unwrap();
            if l.item(chain).unwrap().unlocked {
                unlocked.entry(chain).or_insert(d);
            }
        }
        sim.session(MINUTES, &mut grade);
    }
    assert_eq!(unlocked.len(), 2, "both pieces learnt in three weeks");
    let l = sim.learner();
    for (chain, d) in unlocked {
        let first = sim
            .log
            .iter()
            .find(|(_, s, t)| s.base_id == chain && t.cold_review)
            .map(|(day, _, _)| (*day - day_of(d)).num_days());
        assert!(
            first.is_some_and(|n| n <= 2),
            "chain {chain} unlocked on day {d}, first reviewed {first:?} days later"
        );
        assert!(l.item(chain).unwrap().memory.is_some());
    }
}

fn day_of(d: i64) -> chrono::NaiveDate {
    day(d)
}
