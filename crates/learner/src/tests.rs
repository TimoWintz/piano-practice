use super::*;
use chrono::{Duration, Local, NaiveDate, Utc};
use domain::{Guidance, IndirectCredit, PieceStatus};
use eval::Rating;
use score::Hands;
use std::collections::BTreeMap;

const SEG: i64 = 1;
const SEG2: i64 = 2;
const CHAIN: i64 = 3;
const PIECE: &str = "piece";

const RH60: Step = Step::new(Hands::Right, 60);
const LH60: Step = Step::new(Hands::Left, 60);
const RH80: Step = Step::new(Hands::Right, 80);
const LH80: Step = Step::new(Hands::Left, 80);
const B60: Step = Step::new(Hands::Both, 60);
const B80: Step = Step::new(Hands::Both, 80);
const LH100: Step = Step::new(Hands::Left, 100);
const TOP: Step = Step::TOP;

/// The variant id of `step` of segment `seg`.
fn v(seg: i64, step: Step) -> i64 {
    if step == TOP {
        return seg;
    }
    seg * 100 + ladder::ORDER.iter().position(|&s| s == step).unwrap() as i64
}

fn def(id: i64, kind: ItemKind, parent: Option<i64>, step: Step) -> ItemDef {
    ItemDef {
        id,
        kind,
        parent,
        step,
        piece: PIECE.into(),
        archived: false,
        prerequisites: Vec::new(),
        bars: Bars::default(),
        written: Vec::new(),
    }
}

/// Two segments with every variant, and the whole piece as a chain of
/// them.
fn items() -> Vec<ItemDef> {
    let mut out = Vec::new();
    for seg in [SEG, SEG2] {
        out.push(def(seg, ItemKind::Segment, None, TOP));
        for step in ladder::ORDER.into_iter().filter(|&s| s != TOP) {
            out.push(def(v(seg, step), ItemKind::Segment, Some(seg), step));
        }
    }
    out.push(ItemDef {
        prerequisites: vec![SEG, SEG2],
        ..def(CHAIN, ItemKind::Chain, None, TOP)
    });
    out
}

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
}

/// A take on day `d`, `minute` minutes past 10 a.m.
struct T(TakeRecord);

fn take(id: i64, item: i64, d: u32, minute: i64, rating: Option<Rating>) -> T {
    T(TakeRecord {
        take_id: id,
        item_id: item,
        at: day(d).and_hms_opt(10, 0, 0).unwrap().and_utc() + Duration::minutes(minute),
        day: day(d),
        rating,
        guidance: Guidance::None,
        reached_end: true,
        played: true,
        cold_review: false,
        credit: Vec::new(),
        right_errors: 0,
        left_errors: 0,
        accuracy: Some(1.0),
        duration_ms: 30_000.0,
    })
}

impl T {
    fn cold(mut self) -> T {
        self.0.cold_review = true;
        self
    }
    fn guided(mut self, g: Guidance) -> T {
        self.0.guidance = g;
        self
    }
    fn left_errors(mut self, n: u32) -> T {
        self.0.left_errors = n;
        self.0.accuracy = Some(0.8);
        self
    }
    fn fell_apart(mut self) -> T {
        self.0.accuracy = Some(0.2);
        self
    }
    fn unfinished(mut self) -> T {
        self.0.reached_end = false;
        self
    }
    /// Abandoned before the first note.
    fn empty(mut self) -> T {
        self.0.reached_end = false;
        self.0.played = false;
        self.0.rating = None;
        self.0.accuracy = Some(0.0);
        self.0.credit.clear();
        self
    }
    fn credit(mut self, item: i64, share: f64) -> T {
        self.0.credit.push(IndirectCredit {
            item_id: item,
            share,
        });
        self
    }
}

use Rating::{Again, Easy, Good, Hard};

fn input(takes: Vec<T>) -> Input {
    Input {
        items: items(),
        pieces: [(PIECE.to_string(), PieceStatus::Active)].into(),
        piece_order: vec![PIECE.to_string()],
        takes: takes.into_iter().map(|t| t.0).collect(),
        corrections: BTreeMap::new(),
    }
}

/// Rebuilt at the end of day `d`.
fn at(d: u32) -> At {
    At::new(day(d).and_hms_opt(23, 0, 0).unwrap().and_utc(), day(d))
}

fn state(takes: Vec<T>, d: u32) -> ItemState {
    rebuild(&input(takes), at(d)).item(SEG).unwrap().clone()
}

#[test]
fn an_unplayed_segment_waits_for_its_probe() {
    let s = state(vec![], 1);
    assert_eq!(s.regime, Regime::Unseen);
    assert!(s.probe_pending());
    assert!(s.cold_review_available());
    assert_eq!(s.memory, None);
}

#[test]
fn a_clean_cold_probe_enters_retention() {
    for rating in [Good, Easy] {
        let s = state(vec![take(1, SEG, 1, 0, Some(rating)).cold()], 1);
        assert_eq!(s.regime, Regime::Retention);
        assert_eq!(s.graduated_on, Some(day(1)));
        assert_eq!(s.reviews, 1);
        assert_eq!(s.lapses, 0);
        assert!(s.memory.unwrap().stability > 1.0);
        assert_eq!(s.step, None);
    }
}

#[test]
fn a_probe_that_is_not_clean_enters_the_ladder_where_its_findings_point() {
    let s = state(vec![take(1, SEG, 1, 0, Some(Hard)).cold()], 1);
    assert_eq!((s.regime, s.step), (Regime::Acquisition, Some(B80)));
    assert_eq!(s.memory, None, "a probe that fails does not start FSRS");
    let s = state(
        vec![take(1, SEG, 1, 0, Some(Again)).cold().left_errors(4)],
        1,
    );
    assert_eq!(s.step, Some(LH60));
    let s = state(vec![take(1, SEG, 1, 0, Some(Again)).cold().fell_apart()], 1);
    assert_eq!(s.step, Some(RH60));
}

#[test]
fn skipping_the_probe_starts_at_the_bottom() {
    // The first take is on a variant: the player jumped onto the ladder.
    let s = state(vec![take(1, v(SEG, RH60), 1, 0, Some(Hard))], 1);
    assert_eq!((s.regime, s.step), (Regime::Acquisition, Some(RH60)));
    // A clean take of the segment that is not a cold review (warm, or in
    // practice mode) is not a probe: it counts towards graduation.
    let s = state(vec![take(1, SEG, 1, 0, Some(Good))], 1);
    assert_eq!((s.regime, s.step), (Regime::Acquisition, Some(TOP)));
    assert_eq!(s.clean_days, [day(1)]);
    // A capture failure says nothing.
    let s = state(vec![take(1, SEG, 1, 0, None)], 1);
    assert_eq!(s.regime, Regime::Unseen);
}

#[test]
fn the_ladder_moves_with_each_take() {
    let takes = vec![
        take(1, v(SEG, RH60), 1, 0, Some(Good)),
        take(2, v(SEG, LH60), 1, 1, Some(Hard)),
        take(3, v(SEG, LH60), 1, 2, Some(Easy)),
        take(4, v(SEG, RH80), 1, 3, Some(Good)),
        take(5, v(SEG, LH80), 1, 4, Some(Good)),
        take(6, v(SEG, B60), 1, 5, Some(Good)),
        take(7, v(SEG, B80), 1, 6, Some(Again)),
    ];
    let s = state(takes, 1);
    assert_eq!(s.step, Some(B60));
    assert_eq!(s.takes, 7);
}

#[test]
fn again_at_60_suggests_wait_mode_and_a_wait_pass_returns_to_timed_60() {
    let base = || {
        vec![
            take(1, v(SEG, RH60), 1, 0, Some(Good)),
            take(2, v(SEG, LH60), 1, 1, Some(Again)),
        ]
    };
    let s = state(base(), 1);
    assert_eq!(s.step, Some(LH60));
    assert!(s.wait_suggested);

    // An unfinished wait-mode pass changes nothing.
    let mut takes = base();
    takes.push(
        take(3, v(SEG, LH60), 1, 2, None)
            .guided(Guidance::Wait)
            .unfinished(),
    );
    assert!(state(takes, 1).wait_suggested);

    // A completed one clears the suggestion, at timed 60 %, wherever in
    // the variants it was played.
    let mut takes = base();
    takes.push(take(3, v(SEG, LH80), 1, 2, None).guided(Guidance::Wait));
    let s = state(takes, 1);
    assert!(!s.wait_suggested);
    assert_eq!(s.step, Some(LH60));

    // Played on another hand, or on the segment itself, a completed pass
    // still returns to the step it was suggested at, neither up nor down.
    for item in [SEG, v(SEG, RH60), v(SEG, B80)] {
        let mut takes = base();
        takes.push(take(3, item, 1, 2, None).guided(Guidance::Wait));
        let s = state(takes, 1);
        assert_eq!((s.step, s.wait_suggested), (Some(LH60), false), "{item}");
    }

    // A timed pass on an easier step does not clear it.
    let mut takes = base();
    takes.push(take(3, v(SEG, RH60), 1, 2, Some(Good)));
    let s = state(takes, 1);
    assert_eq!((s.step, s.wait_suggested), (Some(LH60), true));

    // A timed pass at the step clears it.
    let mut takes = base();
    takes.push(take(3, v(SEG, LH60), 1, 2, Some(Good)));
    let s = state(takes, 1);
    assert!(!s.wait_suggested);
    assert_eq!(s.step, Some(RH80));
}

#[test]
fn a_wait_pass_without_a_suggestion_leaves_the_ladder() {
    let takes = vec![
        take(1, SEG, 1, 0, Some(Hard)).cold(),
        take(2, v(SEG, RH60), 1, 1, None).guided(Guidance::Wait),
    ];
    assert_eq!(state(takes, 1).step, Some(B80));
}

#[test]
fn graduation_needs_clean_unguided_takes_on_two_days() {
    let day_one = || {
        vec![
            take(1, SEG, 1, 0, Some(Hard)).cold(),
            take(2, SEG, 1, 1, Some(Good)),
            take(3, SEG, 1, 2, Some(Easy)),
        ]
    };
    let s = state(day_one(), 1);
    assert_eq!((s.regime, s.step), (Regime::Acquisition, Some(TOP)));
    assert_eq!(s.clean_days, [day(1)]);

    // A guided take on day 2 does not count, nor does a clean variant.
    let mut takes = day_one();
    takes.push(take(4, SEG, 2, 0, Some(Good)).guided(Guidance::Metronome));
    takes.push(take(5, v(SEG, B80), 2, 1, Some(Easy)));
    assert_eq!(state(takes, 2).regime, Regime::Acquisition);

    let mut takes = day_one();
    takes.push(take(4, SEG, 3, 0, Some(Good)).cold());
    let s = state(takes, 3);
    assert_eq!(s.regime, Regime::Retention);
    assert_eq!(s.graduated_on, Some(day(3)));
    assert_eq!(s.last_review.unwrap().take_id, 4);
    assert_eq!((s.reviews, s.step), (1, None));

    // A cold graduating take starts FSRS at once.
    assert!(!state(
        {
            let mut t = day_one();
            t.push(take(4, SEG, 3, 0, Some(Good)).cold());
            t
        },
        3
    )
    .awaiting_first_review());

    // A warm one graduates without a memory state: FSRS learns only from
    // cold reviews, and the first one falls due the next practice day.
    let mut takes = day_one();
    takes.push(take(4, SEG, 3, 0, Some(Good)));
    let s = state(takes, 3);
    assert_eq!(
        (s.regime, s.step, s.memory, s.graduated_on),
        (Regime::Retention, None, None, Some(day(3)))
    );
    assert!(s.awaiting_first_review());
    assert_eq!(s.first_review_due(), Some(day(4)));
    assert_eq!((s.reviews, s.last_review), (0, None));
    assert_eq!(s.retrievability(at(3).now), None);
    assert_eq!(s.health(at(3)), Health::Solid);
    assert_eq!(s.health(at(4)), Health::NeedsRefresh);

    // Warm takes after it leave it waiting; its first cold review starts
    // FSRS, whatever the rating.
    let mut takes = day_one();
    takes.push(take(4, SEG, 3, 0, Some(Good)));
    takes.push(take(5, SEG, 3, 1, Some(Good)));
    takes.push(take(6, SEG, 5, 0, Some(Hard)).cold());
    let s = state(takes, 5);
    assert!(!s.awaiting_first_review());
    assert_eq!(s.first_review_due(), None);
    assert_eq!((s.reviews, s.lapses), (1, 0));
    assert_eq!(s.last_review.unwrap().take_id, 6);
    assert_eq!(
        s.graduated_on,
        Some(day(3)),
        "graduation stays where it was"
    );

    // An Again there is a lapse, with its repair.
    let mut takes = day_one();
    takes.push(take(4, SEG, 3, 0, Some(Good)));
    takes.push(take(5, SEG, 4, 0, Some(Again)).cold().left_errors(2));
    let s = state(takes, 4);
    assert_eq!((s.reviews, s.lapses), (1, 1));
    assert!(s.memory.is_some());
    assert_eq!(s.repair.unwrap().step, LH100);
}

/// A segment that graduated from its probe on day 1.
fn graduated() -> Vec<T> {
    vec![take(1, SEG, 1, 0, Some(Good)).cold()]
}

#[test]
fn only_cold_reviews_of_the_segment_update_its_memory() {
    let mut takes = graduated();
    takes.push(take(2, SEG, 2, 0, Some(Again))); // warm
    takes.push(take(3, v(SEG, B80), 3, 0, Some(Again)).cold());
    takes.push(take(4, SEG, 4, 0, Some(Good)).guided(Guidance::Metronome));
    let before = state(graduated(), 1).memory;
    let s = state(takes, 4);
    assert_eq!(s.memory, before);
    assert_eq!((s.reviews, s.lapses), (1, 0));

    let mut takes = graduated();
    takes.push(take(2, SEG, 4, 0, Some(Good)).cold());
    let s = state(takes, 4);
    assert_eq!(s.reviews, 2);
    assert!(s.memory.unwrap().stability > before.unwrap().stability);
    assert_eq!(s.last_review.unwrap().day, day(4));
}

#[test]
fn a_lapse_is_recorded_and_repaired_from_its_findings() {
    let mut takes = graduated();
    takes.push(take(2, SEG, 5, 0, Some(Again)).cold().left_errors(3));
    let before = state(graduated(), 1).memory.unwrap();
    let s = state(takes, 5);
    assert_eq!(s.regime, Regime::Retention, "a lapse stays in retention");
    assert_eq!(s.lapses, 1);
    assert!(s.memory.unwrap().stability < before.stability);
    let repair = s.repair.unwrap();
    assert_eq!(
        (repair.step, repair.take_id, repair.day),
        (LH100, 2, day(5))
    );

    // Without errors in one hand, both hands a step down; only a review
    // that fell apart starts at the bottom.
    let mut takes = graduated();
    takes.push(take(2, SEG, 5, 0, Some(Again)).cold());
    assert_eq!(state(takes, 5).repair.unwrap().step, B80);
    let mut takes = graduated();
    takes.push(take(2, SEG, 5, 0, Some(Again)).cold().fell_apart());
    assert_eq!(state(takes, 5).repair.unwrap().step, RH60);
}

#[test]
fn the_repair_moves_like_the_ladder_and_ends_with_the_day() {
    let lapse = || {
        let mut takes = graduated();
        takes.push(take(2, SEG, 5, 0, Some(Again)).cold().left_errors(3));
        takes
    };
    let mut takes = lapse();
    takes.push(take(3, v(SEG, LH100), 5, 1, Some(Again)));
    let s = state(takes, 5);
    assert_eq!(s.repair.unwrap().step, LH80);

    let mut takes = lapse();
    takes.push(take(3, v(SEG, LH100), 5, 1, Some(Good)));
    assert_eq!(state(takes, 5).repair.unwrap().step, TOP);

    // A clean take of the segment ends it; it was not a cold review, so
    // the memory state is the lapse's.
    let mut takes = lapse();
    takes.push(take(3, v(SEG, LH100), 5, 1, Some(Good)));
    takes.push(take(4, SEG, 5, 2, Some(Good)));
    let s = state(takes, 5);
    assert_eq!(s.repair, None);
    assert_eq!(s.reviews, 2);

    // With a metronome it is not done yet.
    let mut takes = lapse();
    takes.push(take(3, v(SEG, LH100), 5, 1, Some(Good)));
    takes.push(take(4, SEG, 5, 2, Some(Good)).guided(Guidance::Metronome));
    assert!(state(takes, 5).repair.is_some());

    // The next day, it is gone: tomorrow's cold review tests it.
    let s = state(lapse(), 6);
    assert_eq!(s.repair, None);
    assert_eq!(s.lapses, 1);
}

#[test]
fn a_take_that_played_nothing_warms_up_and_starts_nothing() {
    let takes = vec![take(1, SEG, 1, 0, None).empty().cold()];
    let s = state(takes, 1);
    assert_eq!((s.regime, s.started_on, s.takes), (Regime::Unseen, None, 0));
    assert_eq!((s.last_played, s.last_day), (None, None));
    assert!(!s.played_today);
    assert!(s.cold_review_available());
    // Not even in wait mode, nor on a variant.
    let takes = vec![
        take(1, v(SEG, RH60), 1, 0, None)
            .guided(Guidance::Wait)
            .empty(),
        take(2, SEG, 1, 1, None).empty(),
    ];
    let s = state(takes, 1);
    assert_eq!((s.regime, s.started_on), (Regime::Unseen, None));
    assert!(s.cold_review_available());
}

#[test]
fn an_unfinished_wait_mode_pass_does_not_start_the_ladder() {
    let takes = vec![take(1, v(SEG, RH60), 1, 0, None)
        .guided(Guidance::Wait)
        .unfinished()];
    let s = state(takes, 1);
    assert_eq!((s.regime, s.step), (Regime::Unseen, None));
    assert!(!s.cold_review_available(), "its bars were played");
    // Finished, it does.
    let takes = vec![take(1, v(SEG, RH60), 1, 0, None).guided(Guidance::Wait)];
    assert_eq!(state(takes, 1).regime, Regime::Acquisition);
}

#[test]
fn a_hand_that_keeps_failing_at_full_tempo_gets_its_repair_step() {
    let takes = vec![
        take(1, SEG, 1, 0, Some(Hard)).cold(),
        take(2, SEG, 1, 1, Some(Good)),
        take(3, SEG, 1, 2, Some(Again)).left_errors(3),
    ];
    assert_eq!(state(takes, 1).step, Some(B80));
    let takes = vec![
        take(1, SEG, 1, 0, Some(Hard)).cold(),
        take(2, v(SEG, B80), 1, 1, Some(Good)),
        take(3, SEG, 1, 2, Some(Again)).left_errors(3),
        take(4, v(SEG, B80), 1, 3, Some(Good)),
        take(5, SEG, 1, 4, Some(Again)).left_errors(2),
    ];
    assert_eq!(state(takes, 1).step, Some(LH100));
    // Back up from the repair step, and clean at the top: not a repeat.
    let takes = vec![
        take(1, SEG, 1, 0, Some(Hard)).cold(),
        take(2, SEG, 1, 1, Some(Again)).left_errors(3),
        take(3, SEG, 1, 2, Some(Hard)),
        take(4, SEG, 1, 3, Some(Again)).left_errors(2),
    ];
    assert_eq!(state(takes, 1).step, Some(B80));
}

#[test]
fn cold_review_availability_follows_todays_material() {
    // Played yesterday: available today.
    let s = state(graduated(), 2);
    assert!(s.cold_review_available());
    // A variant today warms the segment up.
    let mut takes = graduated();
    takes.push(take(2, v(SEG, RH60), 2, 0, Some(Good)));
    assert!(!state(takes, 2).cold_review_available());
    // So does another item's take that played part of its bars, which is
    // kept as indirect credit.
    let mut takes = graduated();
    takes.push(take(2, CHAIN, 2, 0, Some(Good)).credit(SEG, 0.5));
    let s = state(takes, 2);
    assert!(!s.cold_review_available());
    let c = s.last_credit.unwrap();
    assert_eq!((c.take_id, c.via, c.share), (2, CHAIN, 0.5));
    assert_eq!(s.takes, 1, "credit is not a take of its own");
}

#[test]
fn only_a_full_unguided_pass_is_kept_as_credit() {
    let credit = |later: T| {
        let takes = vec![
            take(1, SEG, 1, 0, Some(Good)).cold(),
            take(2, CHAIN, 2, 0, Some(Good)).cold().credit(SEG, 0.5),
            later,
        ];
        let s = state(takes, 3);
        assert!(!s.cold_review_available(), "the material was played");
        s.last_credit.map(|c| c.take_id)
    };
    // A failed, ungraded or guided take, or one at a lower step, of another
    // item that covers the segment leaves the whole-piece credit as it was.
    for later in [
        take(3, CHAIN, 3, 0, Some(Again)).credit(SEG, 0.5),
        take(3, CHAIN, 3, 0, None).credit(SEG, 0.5),
        take(3, CHAIN, 3, 0, Some(Good))
            .guided(Guidance::Metronome)
            .credit(SEG, 0.5),
        take(3, v(SEG2, RH60), 3, 0, Some(Good)).credit(SEG, 0.25),
    ] {
        assert_eq!(credit(later), Some(2));
    }
    // A later pass replaces it.
    assert_eq!(
        credit(take(3, CHAIN, 3, 0, Some(Hard)).credit(SEG, 0.5)),
        Some(3)
    );
}

#[test]
fn a_failed_cold_chain_before_its_parts_graduate_neither_unlocks_nor_graduates_it() {
    // In Free play, the whole piece cold on the first day, falling apart.
    let l = rebuild(
        &input(vec![take(1, CHAIN, 1, 0, Some(Again)).cold()]),
        at(1),
    );
    let chain = l.item(CHAIN).unwrap();
    assert_eq!(
        (chain.regime, chain.memory, chain.reviews, chain.unlocked),
        (Regime::Unseen, None, 0, false)
    );
    // A pass shows the piece is already learnt.
    let l = rebuild(&input(vec![take(1, CHAIN, 1, 0, Some(Hard)).cold()]), at(1));
    let chain = l.item(CHAIN).unwrap();
    assert_eq!(
        (chain.regime, chain.reviews, chain.unlocked),
        (Regime::Retention, 1, true)
    );
    // Once its parts have graduated, a failed first review starts its memory.
    let takes = vec![
        take(1, SEG, 1, 0, Some(Good)).cold(),
        take(2, SEG2, 1, 1, Some(Good)).cold(),
        take(3, CHAIN, 2, 0, Some(Again)).cold(),
    ];
    let chain = rebuild(&input(takes), at(2)).item(CHAIN).unwrap().clone();
    assert_eq!((chain.regime, chain.reviews), (Regime::Retention, 1));
}

#[test]
fn a_chain_unlocks_once_its_parts_that_are_not_archived_graduate() {
    let learner = |takes: Vec<T>, archive_seg2: bool| {
        let mut input = input(takes);
        if archive_seg2 {
            input
                .items
                .iter_mut()
                .find(|i| i.id == SEG2)
                .unwrap()
                .archived = true;
        }
        rebuild(&input, at(3))
    };
    let l = learner(graduated(), false);
    assert!(!l.item(CHAIN).unwrap().unlocked);
    assert!(l.item(SEG).unwrap().unlocked);
    let l = learner(graduated(), true);
    assert!(l.item(CHAIN).unwrap().unlocked);
    let mut takes = graduated();
    takes.push(take(2, SEG2, 2, 0, Some(Easy)).cold());
    let l = learner(takes, false);
    let chain = l.item(CHAIN).unwrap();
    assert!(chain.unlocked);
    assert_eq!(chain.regime, Regime::Unseen);

    // Its cold reviews give it a memory state, with no ladder.
    let mut takes = graduated();
    takes.push(take(2, SEG2, 2, 0, Some(Easy)).cold());
    takes.push(take(3, CHAIN, 3, 0, Some(Hard)).cold());
    let chain = learner(takes, false).item(CHAIN).unwrap().clone();
    assert_eq!(
        (chain.regime, chain.step, chain.reviews),
        (Regime::Retention, None, 1)
    );

    // A part added later does not lock a chain that has been reviewed,
    // but does lock one that has not.
    let with_new_part = |takes: Vec<T>| {
        let mut input = input(takes);
        input.items.push(def(4, ItemKind::Segment, None, TOP));
        input
            .items
            .iter_mut()
            .find(|i| i.id == CHAIN)
            .unwrap()
            .prerequisites
            .push(4);
        rebuild(&input, at(3))
    };
    let mut takes = graduated();
    takes.push(take(2, SEG2, 2, 0, Some(Easy)).cold());
    takes.push(take(3, CHAIN, 3, 0, Some(Hard)).cold());
    assert!(with_new_part(takes).item(CHAIN).unwrap().unlocked);
    let mut takes = graduated();
    takes.push(take(2, SEG2, 2, 0, Some(Easy)).cold());
    assert!(!with_new_part(takes).item(CHAIN).unwrap().unlocked);
}

#[test]
fn retrievability_falls_with_time() {
    let l = rebuild(&input(graduated()), at(1));
    let s = l.item(SEG).unwrap();
    let reviewed = s.last_review.unwrap().at;
    assert!((s.retrievability(reviewed).unwrap() - 1.0).abs() < 1e-6);
    let stability = s.memory.unwrap().stability as f64;
    let at_s = reviewed + Duration::seconds((stability * 86_400.0) as i64);
    assert!((s.retrievability(at_s).unwrap() - 0.9).abs() < 1e-3);
    let later = s.retrievability(reviewed + Duration::days(60)).unwrap();
    assert!(later < 0.9 && later > 0.0);
    assert_eq!(state(vec![], 1).retrievability(reviewed), None);
}

#[test]
fn health_and_weekly_minutes() {
    let takes = vec![
        take(1, SEG, 1, 0, Some(Good)).cold(),
        take(2, v(SEG2, RH60), 1, 1, Some(Good)),
        take(3, v(SEG2, RH60), 9, 0, Some(Good)),
    ];
    let l = rebuild(&input(takes), at(1));
    assert_eq!(
        l.health(),
        HealthSummary {
            not_started: 1, // the chain
            learning: 1,
            solid: 1,
            needs_refresh: 0
        }
    );
    // Two months on, the graduated segment needs a refresh.
    let input2 = input(vec![
        take(1, SEG, 1, 0, Some(Good)).cold(),
        take(2, v(SEG2, RH60), 1, 1, Some(Good)),
    ]);
    let later = At::new(at(1).now + Duration::days(60), day(1) + Duration::days(60));
    assert_eq!(rebuild(&input2, later).health().needs_refresh, 1);

    // A paused piece is left out of the repertoire's health, not its own.
    let mut paused = input(graduated());
    paused.pieces.clear();
    let l = rebuild(&paused, at(1));
    assert_eq!(l.health(), HealthSummary::default());
    assert_eq!(l.piece_health(PIECE).solid, 1);

    // Minutes: 30 s takes, in the seven practice days ending today.
    let l = rebuild(
        &input(vec![
            take(1, SEG, 1, 0, Some(Good)),
            take(2, SEG, 3, 0, Some(Good)),
            take(3, SEG, 9, 0, None),
            take(4, SEG, 9, 1, Some(Good)),
        ]),
        at(9),
    );
    assert_eq!(l.weekly_minutes(), 1.5);
    assert_eq!(l.minutes_by_day()[&day(1)], 0.5);
}

#[test]
fn the_rebuild_is_deterministic_and_reads_no_clock() {
    let takes = || {
        vec![
            take(1, SEG, 1, 0, Some(Hard)).cold(),
            take(2, v(SEG, B80), 1, 1, Some(Good)),
            take(3, SEG, 1, 2, Some(Good)),
            take(4, SEG, 2, 0, Some(Easy)).cold(),
            take(5, CHAIN, 3, 0, Some(Good)).cold().credit(SEG, 0.5),
            take(6, SEG, 4, 0, Some(Again)).cold().left_errors(2),
            take(7, v(SEG2, RH60), 4, 1, Some(Again)),
        ]
    };
    let a = rebuild(&input(takes()), at(4));
    let mut shuffled = takes();
    shuffled.reverse();
    shuffled.swap(1, 4);
    let b = rebuild(&input(shuffled), at(4));
    assert_eq!(a, b);
    assert_eq!(a, rebuild(&input(takes()), at(4)));
    assert_eq!(a.item(SEG).unwrap().lapses, 1);

    // Rebuilt earlier, later takes are left out.
    let early = rebuild(&input(takes()), at(1));
    let s = early.item(SEG).unwrap();
    assert_eq!((s.regime, s.takes), (Regime::Acquisition, 3));
}

#[test]
fn variants_resolve_to_their_segment_and_step() {
    let l = rebuild(&input(vec![]), at(1));
    assert_eq!(l.base_of(v(SEG, LH80)), Some((SEG, LH80)));
    assert_eq!(l.base_of(SEG), Some((SEG, TOP)));
    assert_eq!(l.variant(SEG, LH80), Some(v(SEG, LH80)));
    assert_eq!(l.variant(SEG, TOP), Some(SEG));
    assert_eq!(l.ladder(SEG).unwrap().bottom(), RH60);
    assert!(l.ladder(CHAIN).is_none());
}

#[test]
fn the_practice_day_rolls_over_at_4am_local() {
    use chrono::TimeZone;
    let before = Local.with_ymd_and_hms(2026, 12, 10, 3, 59, 0).unwrap();
    let after = Local.with_ymd_and_hms(2026, 12, 10, 4, 0, 0).unwrap();
    assert_eq!(At::local(before).today, day(9));
    assert_eq!(At::local(after).today, day(10));
    assert_eq!(At::local(after).now, after.with_timezone(&Utc));
}

#[test]
fn a_segment_without_variants_climbs_only_itself() {
    let input = Input {
        items: vec![def(SEG, ItemKind::Segment, None, TOP)],
        pieces: [(PIECE.to_string(), PieceStatus::Active)].into(),
        piece_order: vec![PIECE.to_string()],
        takes: vec![
            take(1, SEG, 1, 0, Some(Again)).cold().left_errors(3).0,
            take(2, SEG, 1, 1, Some(Good)).0,
            take(3, SEG, 2, 0, Some(Good)).cold().0,
        ],
        corrections: BTreeMap::new(),
    };
    let l = rebuild(&input, at(1));
    assert_eq!(l.item(SEG).unwrap().step, Some(TOP));
    assert_eq!(l.ladder(SEG).unwrap().steps().collect::<Vec<_>>(), [TOP]);
    assert_eq!(
        rebuild(&input, at(2)).item(SEG).unwrap().regime,
        Regime::Retention
    );
}

#[test]
fn archived_variants_are_not_offered() {
    let mut input = input(vec![]);
    input
        .items
        .iter_mut()
        .find(|i| i.id == v(SEG, LH60))
        .unwrap()
        .archived = true;
    let l = rebuild(&input, at(1));
    assert_eq!(l.variant(SEG, LH60), None);
    assert!(!l.ladder(SEG).unwrap().has(LH60));
    // Its takes still count for its segment.
    assert_eq!(l.base_of(v(SEG, LH60)), Some((SEG, LH60)));
}

#[test]
fn takes_of_unknown_items_count_only_as_minutes() {
    let l = rebuild(&input(vec![take(1, 999, 1, 0, Some(Good))]), at(1));
    assert_eq!(l.weekly_minutes(), 0.5);
    assert!(l.items().all(|i| i.takes == 0));
}

#[test]
fn next_memory_is_what_a_cold_review_would_leave() {
    let l = rebuild(&input(graduated()), at(1));
    let s = l.item(SEG).unwrap();
    let later = at(10);
    let good = s.next_memory(Good, later).unwrap();
    let again = s.next_memory(Again, later).unwrap();
    assert!(good.stability > s.memory.unwrap().stability);
    assert!(again.stability < s.memory.unwrap().stability);
    // It is what the review then does.
    let mut takes = graduated();
    takes.push(take(2, SEG, 10, 0, Some(Good)).cold());
    assert_eq!(state(takes, 10).memory, Some(good));
    // Without a memory state, the state a first review would start.
    let fresh = state(vec![], 1);
    assert_eq!(fresh.next_memory(Good, at(1)), s.memory);
}

#[test]
fn start_day_and_take_length_are_kept() {
    let mut slow = take(2, v(SEG, B60), 2, 0, Some(Good));
    slow.0.duration_ms = 50_000.0;
    let s = state(vec![take(1, SEG, 1, 0, Some(Hard)).cold(), slow], 2);
    assert_eq!(s.started_on, Some(day(1)));
    // 30 s at full tempo, and 50 s at 60 % (30 s at full tempo).
    assert!((s.take_secs.unwrap() - 30.0).abs() < 1e-9);
    // A wait-mode pass is untimed and left out.
    let mut wait = take(3, v(SEG, B60), 2, 1, None).guided(Guidance::Wait);
    wait.0.duration_ms = 600_000.0;
    let s = state(vec![take(1, SEG, 1, 0, Some(Hard)).cold(), wait], 2);
    assert!((s.take_secs.unwrap() - 30.0).abs() < 1e-9);
    assert_eq!(state(vec![], 1).take_secs, None);
}

#[test]
fn bar_spans_overlap() {
    assert!(Bars::new(0, 3).overlaps(Bars::new(3, 6)));
    assert!(!Bars::new(0, 3).overlaps(Bars::new(4, 6)));
    assert!(Bars::new(0, 20).overlaps(Bars::new(4, 6)));
    assert_eq!(Bars::new(4, 7).measures(), 4);
}

#[test]
fn an_unfinished_take_does_not_count_for_take_length() {
    let mut cut = take(2, SEG, 2, 0, Some(Again)).unfinished();
    cut.0.duration_ms = 3_000.0;
    let s = state(vec![take(1, SEG, 1, 0, Some(Hard)).cold(), cut], 2);
    assert!((s.take_secs.unwrap() - 30.0).abs() < 1e-9);
    assert_eq!(s.last_day, Some(day(2)));
}

/// `takes` with the player's corrected grades.
fn corrected(takes: Vec<T>, corrections: &[(i64, Rating)]) -> Input {
    Input {
        corrections: corrections.iter().copied().collect(),
        ..input(takes)
    }
}

#[test]
fn a_corrected_again_to_good_moves_the_ladder_up() {
    let takes = || {
        vec![
            take(1, SEG, 1, 0, Some(Again)).cold().fell_apart(),
            take(2, v(SEG, RH60), 1, 1, Some(Again)),
        ]
    };
    // As the evaluator graded it: Again at 60 % stays, and suggests wait mode.
    let s = state(takes(), 1);
    assert_eq!(s.step, Some(RH60));
    assert!(s.wait_suggested);
    // The player said Good: up past the step played.
    let l = rebuild(&corrected(takes(), &[(2, Good)]), at(1));
    let s = l.item(SEG).unwrap();
    assert_eq!(s.step, Some(LH60));
    assert!(!s.wait_suggested);
}

#[test]
fn a_corrected_good_to_again_on_a_cold_review_is_a_lapse() {
    let takes = || {
        let mut t = graduated();
        t.push(take(2, SEG, 5, 0, Some(Good)).cold());
        t
    };
    let s = state(takes(), 5);
    assert_eq!((s.reviews, s.lapses), (2, 0));
    assert!(s.repair.is_none());

    let l = rebuild(&corrected(takes(), &[(2, Again)]), at(5));
    let s = l.item(SEG).unwrap();
    assert_eq!((s.reviews, s.lapses), (2, 1));
    assert_eq!(s.last_review.unwrap().rating, Again);
    assert!(s.repair.is_some(), "the lapse is repaired today");
}

#[test]
fn a_correction_counts_only_for_a_graded_take_and_rebuilds_the_same() {
    // A wait-mode pass is ungraded: a stray correction does not grade it.
    let takes = || {
        vec![
            take(1, SEG, 1, 0, Some(Again)).cold().fell_apart(),
            take(2, v(SEG, RH60), 1, 1, None).guided(Guidance::Wait),
        ]
    };
    assert_eq!(
        rebuild(&corrected(takes(), &[(2, Good)]), at(1)),
        rebuild(&input(takes()), at(1))
    );
    // Corrections give the same state whatever order the takes come in.
    let mut a = vec![
        take(1, SEG, 1, 0, Some(Good)).cold(),
        take(2, SEG, 3, 0, Some(Good)).cold(),
        take(3, v(SEG, B80), 3, 5, Some(Again)),
    ];
    let forward = rebuild(
        &corrected(std::mem::take(&mut a), &[(2, Hard), (3, Good)]),
        at(3),
    );
    let backward = rebuild(
        &corrected(
            vec![
                take(3, v(SEG, B80), 3, 5, Some(Again)),
                take(2, SEG, 3, 0, Some(Good)).cold(),
                take(1, SEG, 1, 0, Some(Good)).cold(),
            ],
            &[(3, Good), (2, Hard)],
        ),
        at(3),
    );
    assert_eq!(forward, backward);
    assert_eq!(forward.item(SEG).unwrap().last_review.unwrap().rating, Hard);
}

#[test]
fn acquired_on_records_only_acquisition_entry_and_piece_order_follows_input() {
    // Clean cold probe: straight to retention, never entered acquisition.
    let clean_probe = state(vec![take(1, SEG, 1, 0, Some(Good)).cold()], 1);
    assert_eq!(clean_probe.started_on, Some(day(1)));
    assert_eq!(clean_probe.acquired_on, None);

    // Failed cold probe: enters acquisition on day 1, keeps acquired_on
    // even after graduating on day 2.
    let acq = state(
        vec![
            take(1, SEG, 1, 0, Some(Hard)).cold(),
            take(2, SEG, 1, 5, Some(Good)),
            take(3, SEG, 2, 0, Some(Good)),
        ],
        2,
    );
    assert!(acq.graduated());
    assert_eq!(acq.started_on, Some(day(1)));
    assert_eq!(acq.acquired_on, Some(day(1)));

    // Library piece order follows Input::piece_order.
    let mut inp = input(Vec::new());
    inp.piece_order = vec!["z".into(), "a".into(), "m".into()];
    let l = rebuild(&inp, at(1));
    assert_eq!(l.piece_order("z"), 0);
    assert_eq!(l.piece_order("a"), 1);
    assert_eq!(l.piece_order("m"), 2);
    assert_eq!(l.piece_order("unknown"), usize::MAX);
}

#[test]
fn a_learner_moved_on_is_the_learner_rebuilt_then() {
    let i = input(vec![
        take(1, SEG, 1, 0, Some(Good)),
        take(2, SEG, 2, 0, Some(Good)),
        take(3, SEG2, 2, 30, Some(Hard)),
    ]);
    let at_minute = |m: i64| {
        At::new(
            day(2).and_hms_opt(10, 0, 0).unwrap().and_utc() + Duration::minutes(m),
            day(2),
        )
    };
    // No take between: moved.
    let early = rebuild(&i, at_minute(5));
    assert_eq!(
        rebuild_later(early.clone(), &i, at_minute(20)),
        rebuild(&i, at_minute(20))
    );
    // A take between, and another day: rebuilt, with the same result.
    assert_eq!(
        rebuild_later(early.clone(), &i, at_minute(40)),
        rebuild(&i, at_minute(40))
    );
    assert_eq!(rebuild_later(early, &i, at(3)), rebuild(&i, at(3)));
}
