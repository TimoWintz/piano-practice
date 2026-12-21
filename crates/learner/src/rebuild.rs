//! The rebuild: every take in the order it was played, moving each item
//! through its regimes.

use crate::{
    At, Credit, Input, ItemKind, ItemState, Ladder, Learner, Regime, Repair, Review, Step,
    TakeRecord, DESIRED_RETENTION, GRADUATION_DAYS,
};
use chrono::NaiveDate;
use domain::Guidance;
use eval::Rating;
use fsrs::FSRS;
use score::Hand;
use std::collections::BTreeMap;

/// What the rebuild tracks beside an item's public state.
#[derive(Default)]
pub(crate) struct Scratch {
    /// The failing hand of the last graded take of the segment itself, if
    /// it was an `Again` with errors in one hand: a second in a row makes
    /// the hand's repair step worth offering.
    top_again_hand: Option<Hand>,
}

/// [`rebuild`] at `at`, given `l` rebuilt from the same `input` earlier
/// on the same practice day. [`rebuild`] reads the time only to leave out
/// later takes and to tell which were played today, so when no take of
/// `input` falls between the two times, `l` is moved to `at` instead of
/// rebuilt.
pub fn rebuild_later(l: Learner, input: &Input, at: At) -> Learner {
    let from = l.at;
    let unchanged = at.today == from.today
        && at.now >= from.now
        && !input
            .takes
            .iter()
            .any(|t| t.at > from.now && t.at <= at.now);
    if unchanged {
        Learner { at, ..l }
    } else {
        rebuild(input, at)
    }
}

/// The learning state at `at`, from `input`. Takes are taken in the order
/// they were played (then by id), whatever order `input` holds them in;
/// takes played after `at.now` are left out, and takes of items `input`
/// does not define count only towards the practice minutes.
pub fn rebuild(input: &Input, at: At) -> Learner {
    let fsrs = FSRS::default();
    let mut items: BTreeMap<i64, ItemState> = BTreeMap::new();
    let mut variants = BTreeMap::new();
    let mut archived = Vec::new();
    let mut prerequisites = BTreeMap::new();
    for def in &input.items {
        match def.parent {
            None => {
                items.insert(def.id, ItemState::new(def));
                if def.kind == ItemKind::Chain {
                    prerequisites.insert(def.id, def.prerequisites.clone());
                }
            }
            Some(p) => {
                variants.insert(def.id, (p, def.step));
                if def.archived {
                    archived.push(def.id);
                }
            }
        }
    }
    variants.retain(|_, (p, _)| items.contains_key(p));
    let mut playable: BTreeMap<(i64, Step), i64> = BTreeMap::new();
    for (&id, &(p, step)) in variants.iter().filter(|(id, _)| !archived.contains(id)) {
        playable.entry((p, step)).or_insert(id);
    }
    let mut steps: BTreeMap<i64, Vec<Step>> = BTreeMap::new();
    for &(p, step) in playable.keys() {
        steps.entry(p).or_default().push(step);
    }
    let ladders: BTreeMap<i64, Ladder> = items
        .iter()
        .filter(|(_, item)| item.kind == ItemKind::Segment)
        .map(|(&id, _)| (id, Ladder::new(steps.remove(&id).unwrap_or_default())))
        .collect();

    // The player's corrected grades replace the evaluator's.
    let corrected: Vec<TakeRecord> = input
        .takes
        .iter()
        .filter(|t| t.at <= at.now)
        .map(|t| match (t.rating, input.corrections.get(&t.take_id)) {
            (Some(_), Some(&r)) => TakeRecord {
                rating: Some(r),
                ..t.clone()
            },
            _ => t.clone(),
        })
        .collect();
    let mut takes: Vec<&TakeRecord> = corrected.iter().collect();
    takes.sort_by_key(|t| (t.at, t.take_id));

    let mut minutes: BTreeMap<NaiveDate, f64> = BTreeMap::new();
    let mut scratch: BTreeMap<i64, Scratch> = BTreeMap::new();
    // Each base item's timed takes: total seconds at full tempo, and count.
    let mut timed: BTreeMap<i64, (f64, u32)> = BTreeMap::new();
    for t in takes {
        *minutes.entry(t.day).or_default() += t.duration_ms / 60_000.0;
        let base_step = match items.get(&t.item_id) {
            Some(_) => Some((t.item_id, Step::TOP)),
            None => variants.get(&t.item_id).copied(),
        };
        let Some((base, step)) = base_step else {
            continue;
        };
        // Only a pass at full tempo in both hands, unguided, stands in for
        // a review of the material it covers. Any take plays it, though.
        let credits = step == Step::TOP
            && t.guidance == Guidance::None
            && t.rating.is_some_and(|r| r != Rating::Again);
        for c in t
            .credit
            .iter()
            .filter(|c| t.played && c.item_id != base && c.share > 0.0)
        {
            if let Some(other) = items.get_mut(&c.item_id) {
                if credits {
                    other.last_credit = Some(Credit {
                        take_id: t.take_id,
                        via: t.item_id,
                        at: t.at,
                        day: t.day,
                        share: c.share,
                        rating: t.rating,
                    });
                }
                other.played_today |= t.day == at.today;
            }
        }
        // Whether a chain's parts have all graduated by this take.
        let parts_ready = prerequisites.get(&base).is_some_and(|parts| {
            parts
                .iter()
                .all(|p| items.get(p).is_none_or(|i| i.archived || i.graduated()))
        });
        let item = items.get_mut(&base).expect("variants point at items");
        if !t.played {
            // Nothing was played: nothing is warmed up, started or learnt,
            // and it is not a take of the item (the planner counts a
            // segment's first take, cold, as its probe).
            continue;
        }
        item.takes += 1;
        item.last_played = Some(t.at);
        item.last_day = Some(t.day);
        item.started_on.get_or_insert(t.day);
        if t.guidance != Guidance::Wait
            && t.reached_end
            && t.duration_ms > 0.0
            && step.tempo_percent > 0
        {
            let e = timed.entry(base).or_default();
            e.0 += t.duration_ms / 1000.0 * step.tempo_percent as f64 / 100.0;
            e.1 += 1;
        }
        item.played_today |= t.day == at.today;
        match item.kind {
            ItemKind::Chain => {
                // Before its parts have graduated, a chain played in Free
                // play starts its memory only on a pass: a failed take
                // shows it is not learnt, and must not unlock it.
                let passed = t.rating.is_some_and(|r| r != Rating::Again);
                let starts = parts_ready || item.memory.is_some() || passed;
                if step == Step::TOP && t.cold_review && starts {
                    review(&fsrs, item, t);
                }
            }
            ItemKind::Segment => {
                let ladder = &ladders[&base];
                let scratch = scratch.entry(base).or_default();
                segment_take(&fsrs, item, ladder, scratch, step, t);
            }
        }
    }

    for (id, (secs, n)) in timed {
        if let Some(item) = items.get_mut(&id) {
            item.take_secs = Some(secs / n as f64);
        }
    }
    for item in items.values_mut() {
        if item.repair.is_some_and(|r| r.day != at.today) {
            item.repair = None;
        }
        if item.regime == Regime::Retention && item.repair.is_none() {
            item.wait_suggested = false;
        }
    }
    let graduated: BTreeMap<i64, bool> = items
        .iter()
        .map(|(&id, i)| (id, i.archived || i.graduated()))
        .collect();
    for (id, parts) in prerequisites {
        let ready = parts
            .iter()
            .all(|p| graduated.get(p).copied().unwrap_or(true));
        let chain = items.get_mut(&id).expect("chains are items");
        chain.unlocked = ready || chain.memory.is_some();
    }

    let mut piece_order = BTreeMap::new();
    for (i, piece) in input.piece_order.iter().enumerate() {
        piece_order.entry(piece.clone()).or_insert(i);
    }

    Learner {
        at,
        items,
        ladders,
        variants,
        playable,
        pieces: input.pieces.clone(),
        piece_order,
        minutes,
    }
}

pub(crate) fn rated(next: fsrs::NextStates, rating: Rating) -> fsrs::ItemState {
    match rating {
        Rating::Again => next.again,
        Rating::Hard => next.hard,
        Rating::Good => next.good,
        Rating::Easy => next.easy,
    }
}

/// Initialise or update an item's memory state from a review.
fn review(fsrs: &FSRS, item: &mut ItemState, t: &TakeRecord) {
    let Some(rating) = t.rating else {
        return;
    };
    let days = item
        .last_review
        .map(|r| (t.day - r.day).num_days().max(0) as u32)
        .unwrap_or(0);
    let Ok(next) = fsrs.next_states(item.memory.map(Into::into), DESIRED_RETENTION, days) else {
        return;
    };
    let state = rated(next, rating);
    if item.regime == Regime::Retention && rating == Rating::Again {
        item.lapses += 1;
    }
    item.memory = Some(state.memory.into());
    item.last_review = Some(Review {
        take_id: t.take_id,
        at: t.at,
        day: t.day,
        rating,
    });
    item.reviews += 1;
    if item.regime != Regime::Retention {
        graduate(item, t.day);
    }
}

/// Move an item into retention.
fn graduate(item: &mut ItemState, day: NaiveDate) {
    item.regime = Regime::Retention;
    item.graduated_on = Some(day);
    item.step = None;
    item.clean_days.clear();
    item.wait_suggested = false;
}

fn clean(rating: Option<Rating>) -> bool {
    matches!(rating, Some(Rating::Good | Rating::Easy))
}

/// Apply a take of a segment, or of one of its variants (`step`).
fn segment_take(
    fsrs: &FSRS,
    item: &mut ItemState,
    ladder: &Ladder,
    scratch: &mut Scratch,
    step: Step,
    t: &TakeRecord,
) {
    if item.regime == Regime::Unseen {
        if step == Step::TOP && t.cold_review {
            // The cold probe.
            match t.outcome() {
                Some(o) if clean(Some(o.rating)) => review(fsrs, item, t),
                Some(o) => {
                    item.regime = Regime::Acquisition;
                    item.acquired_on.get_or_insert(t.day);
                    item.step = Some(ladder.entry(o));
                }
                None => {}
            }
            return;
        }
        if t.guidance != Guidance::Wait && t.rating.is_none() {
            // A capture failure says nothing.
            return;
        }
        if t.guidance == Guidance::Wait && !t.reached_end {
            // Nor does a wait-mode pass left unfinished, as on the ladder.
            return;
        }
        item.regime = Regime::Acquisition;
        item.acquired_on.get_or_insert(t.day);
        item.step = Some(ladder.bottom());
    }

    if item.regime == Regime::Retention && step == Step::TOP && t.cold_review {
        review(fsrs, item, t);
        scratch.top_again_hand = None;
        item.wait_suggested = false;
        item.repair = match t.outcome() {
            Some(o) if o.rating == Rating::Again => Some(Repair {
                step: ladder.repair(o),
                take_id: t.take_id,
                day: t.day,
            }),
            _ => None,
        };
        return;
    }

    // The step that moves: the ladder's, or today's repair.
    let current = match item.regime {
        Regime::Acquisition => item.step,
        _ => item.repair.filter(|r| r.day == t.day).map(|r| r.step),
    };
    let Some(current) = current else {
        return;
    };

    let next = if t.guidance == Guidance::Wait {
        if !t.reached_end {
            return;
        }
        // Wait mode is suggested only at a 60 % step: a completed pass,
        // on whichever variant, returns to that step, timed.
        item.wait_suggested = false;
        current
    } else {
        let Some(o) = t.outcome() else {
            return;
        };
        let persistent = if step == Step::TOP {
            let failing = (o.rating == Rating::Again)
                .then_some(o.failing_hand)
                .flatten();
            let again = failing.is_some() && failing == scratch.top_again_hand;
            scratch.top_again_hand = failing;
            again
        } else {
            false
        };
        let m = ladder.after_take(current, step, o, persistent);
        if let Some(w) = m.wait {
            item.wait_suggested = w;
        }
        if item.regime == Regime::Retention
            && step == Step::TOP
            && t.guidance == Guidance::None
            && clean(t.rating)
        {
            // The repair is done: played clean without help.
            item.repair = None;
            item.wait_suggested = false;
            return;
        }
        if item.regime == Regime::Acquisition
            && step == Step::TOP
            && t.guidance == Guidance::None
            && clean(t.rating)
        {
            if !item.clean_days.contains(&t.day) {
                item.clean_days.push(t.day);
            }
            if item.clean_days.len() >= GRADUATION_DAYS {
                if t.cold_review {
                    review(fsrs, item, t);
                } else {
                    graduate(item, t.day);
                }
                scratch.top_again_hand = None;
                return;
            }
        }
        m.step
    };
    match item.regime {
        Regime::Acquisition => item.step = Some(next),
        _ => {
            if let Some(r) = item.repair.as_mut() {
                r.step = next;
            }
        }
    }
}
