//! What the player knows, rebuilt from the event log (docs/DESIGN.md, Core
//! learning model): each segment's regime and acquisition ladder step, the
//! FSRS memory state of everything in retention, the repair to offer after
//! a lapse, which chains are unlocked, and the repertoire's health.
//!
//! The rebuild is pure: [`rebuild`] takes the items, the takes (as
//! `practice::history::rebuild` decides them, in the order they were
//! played) and the time to rebuild at, and reads no clock and no log
//! (`schedule::load` gathers that input from the event log). Takes
//! recorded in Free play count like any other.
//!
//! # Regimes
//!
//! A segment starts [`Regime::Unseen`]. Its first take decides where it
//! goes:
//!
//! - A cold review of the segment itself (both hands at 100 %) is the cold
//!   probe. `Good` or `Easy` enters [`Regime::Retention`], with FSRS
//!   initialised from that review; `Hard` or `Again` enters
//!   [`Regime::Acquisition`] at the step its findings point to
//!   ([`Ladder::entry`]).
//! - Any other take (a variant, a warm or guided take: the player jumped
//!   straight onto the ladder) enters acquisition at the bottom, and then
//!   moves the ladder as an acquisition take.
//!
//! In acquisition, timed graded takes move the ladder
//! ([`Ladder::after_take`]); an `Again` at 60 % suggests wait mode, and a
//! completed wait-mode pass clears the suggestion and returns the ladder to
//! timed 60 %. Unguided `Good` or `Easy` takes of the segment itself on
//! [`GRADUATION_DAYS`] different practice days graduate it into retention.
//! FSRS only ever learns from cold reviews: if the graduating take was
//! one, FSRS is initialised from it; if it was warm, the segment graduates
//! without a memory state, [awaiting its first cold
//! review](ItemState::awaiting_first_review), which falls due
//! [`FIRST_REVIEW_AFTER_DAYS`] after graduation and initialises FSRS.
//!
//! A grade the player corrected in a take's report replaces the evaluator's
//! everywhere here ([`Input::corrections`]).
//!
//! In retention, only cold reviews of the segment itself update FSRS. An
//! `Again` is a lapse: FSRS records it, and a repair mini-block is offered
//! for the rest of that practice day, starting at the step the findings
//! point to ([`Ladder::repair`]) and moved by later takes that day like the
//! ladder.
//!
//! A chain (a piece's whole-piece item) has no ladder: its cold reviews
//! update FSRS, and it is unlocked for scheduling once every part that is
//! not archived has graduated. Once it has a memory state it stays
//! unlocked, even if a part is added to it later.

pub mod ladder;

pub use ladder::{Ladder, Step};

use chrono::{DateTime, Duration, Local, NaiveDate, Utc};
use domain::IndirectCredit;
use domain::{Guidance, PieceStatus};
use eval::Rating;
use fsrs::{MemoryState, FSRS};
use score::Hand;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The retention FSRS schedules for, and below which an item in retention
/// needs a refresh.
pub const DESIRED_RETENTION: f32 = 0.9;

/// How many different practice days need a clean, unguided take of the
/// segment itself before it graduates.
pub const GRADUATION_DAYS: usize = 2;

/// A segment that graduated on a warm take awaits its first cold review,
/// due this many practice days after it graduated.
pub const FIRST_REVIEW_AFTER_DAYS: i64 = 1;

/// A take fell apart when fewer than this share of its expected notes were
/// played right: only then does a probe or a lapse start at the bottom.
pub const SEVERE_BELOW: f64 = 0.5;

/// The share of a take's note errors one hand must hold to be the failing
/// hand.
pub const FAILING_HAND_SHARE: f64 = 0.8;

/// When to rebuild at: the instant, and the practice day it falls in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct At {
    pub now: DateTime<Utc>,
    pub today: NaiveDate,
}

impl At {
    pub fn new(now: DateTime<Utc>, today: NaiveDate) -> At {
        At { now, today }
    }

    /// `now` on this machine, the practice day rolling over in local time
    /// like the log's ([`domain::practice_day`]).
    pub fn local(now: DateTime<Local>) -> At {
        At {
            now: now.with_timezone(&Utc),
            today: domain::practice_day(now),
        }
    }
}

// ---------------------------------------------------------------- input

/// What kind of base item: a segment learnt through the ladder, or a chain
/// (a whole piece) reviewed only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    Segment,
    Chain,
}

/// The unfolded measures an item covers, first and last inclusive (as
/// `store::SegmentRow` holds them): where it sits in the score, and which
/// items share bars. Unfolded: two passes of one repeat are different
/// measures here, though they play the same written bars (the same
/// material, to `practice::history`, which decides what is cold).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Bars {
    pub start: usize,
    pub end: usize,
}

impl Bars {
    pub fn new(start: usize, end: usize) -> Bars {
        Bars { start, end }
    }

    /// Whether the two spans share a measure.
    pub fn overlaps(self, other: Bars) -> bool {
        self.start <= other.end && other.start <= self.end
    }

    /// How many unfolded measures it covers.
    pub fn measures(self) -> usize {
        self.end.saturating_sub(self.start) + 1
    }
}

/// Whether two items of one piece play some of the same bars: the same
/// written measures, as `practice::history` folds the passes of a repeat
/// together. Where either's written measures are not known (empty), their
/// unfolded bars stand in.
pub fn share_bars(a: Bars, a_written: &[usize], b: Bars, b_written: &[usize]) -> bool {
    if a_written.is_empty() || b_written.is_empty() {
        return a.overlaps(b);
    }
    a_written.iter().any(|m| b_written.binary_search(m).is_ok())
}

/// An item of the log as the learner needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemDef {
    pub id: i64,
    pub kind: ItemKind,
    /// For a hand or tempo variant, its segment (or chain).
    pub parent: Option<i64>,
    /// The variant's hands and tempo share; [`Step::TOP`] for a base item.
    pub step: Step,
    /// The score revision of its piece.
    pub piece: String,
    pub archived: bool,
    /// For a chain, the items it is made of.
    pub prerequisites: Vec<i64>,
    /// The unfolded measures it covers.
    pub bars: Bars,
    /// The written measures it plays, ascending, each once (see
    /// [`share_bars`]); empty if not known.
    pub written: Vec<usize>,
}

/// A take as the learner needs it, its cold-review decision and credit
/// made again from the whole log.
#[derive(Clone, Debug, PartialEq)]
pub struct TakeRecord {
    pub take_id: i64,
    /// The item played: a base item or a variant.
    pub item_id: i64,
    pub at: DateTime<Utc>,
    pub day: NaiveDate,
    /// `None` when ungraded (a wait-mode take, a capture failure).
    pub rating: Option<Rating>,
    pub guidance: Guidance,
    /// Played to the end of its item: how a wait-mode pass is complete.
    pub reached_end: bool,
    /// Whether it reached any of the item's material. A take abandoned
    /// before its first note, or that captured nothing, did not: it warms
    /// nothing up and starts nothing.
    pub played: bool,
    pub cold_review: bool,
    pub credit: Vec<IndirectCredit>,
    /// Wrong and missed notes in each hand.
    pub right_errors: u32,
    pub left_errors: u32,
    /// The share of expected notes played right, if any were expected.
    pub accuracy: Option<f64>,
    pub duration_ms: f64,
}

impl TakeRecord {
    /// The hand the take's note errors sit in, if they sit in one.
    pub fn failing_hand(&self) -> Option<Hand> {
        let (r, l) = (self.right_errors as f64, self.left_errors as f64);
        let total = r + l;
        if total == 0.0 {
            None
        } else if r >= FAILING_HAND_SHARE * total {
            Some(Hand::Right)
        } else if l >= FAILING_HAND_SHARE * total {
            Some(Hand::Left)
        } else {
            None
        }
    }

    fn outcome(&self) -> Option<ladder::Outcome> {
        Some(ladder::Outcome {
            rating: self.rating?,
            failing_hand: self.failing_hand(),
            severe: self.accuracy.is_some_and(|a| a < SEVERE_BELOW),
        })
    }
}

/// Everything a rebuild reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Input {
    pub items: Vec<ItemDef>,
    /// Each piece's practice status, by score revision; a piece missing
    /// here is paused.
    pub pieces: BTreeMap<String, PieceStatus>,
    /// Score revisions in library order (as added), used to break ties
    /// deterministically when choosing which unstarted Active piece to open.
    pub piece_order: Vec<String>,
    pub takes: Vec<TakeRecord>,
    /// The player's corrected grade of a take, by take id: it replaces the
    /// evaluator's for everything the learner decides (FSRS, the ladder,
    /// graduation, lapses and repair). An ungraded take stays ungraded.
    pub corrections: BTreeMap<i64, Rating>,
}

// ---------------------------------------------------------------- output

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Regime {
    /// Never played: a segment waits for its cold probe, a chain for its
    /// first cold review.
    Unseen,
    /// On the ladder.
    Acquisition,
    /// Has an FSRS memory state, updated by cold reviews.
    Retention,
}

/// An FSRS memory state.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    /// Days until retrievability falls to 90 %.
    pub stability: f32,
    /// From 1 to 10.
    pub difficulty: f32,
}

impl From<MemoryState> for Memory {
    fn from(m: MemoryState) -> Memory {
        Memory {
            stability: m.stability,
            difficulty: m.difficulty,
        }
    }
}

impl From<Memory> for MemoryState {
    fn from(m: Memory) -> MemoryState {
        MemoryState {
            stability: m.stability,
            difficulty: m.difficulty,
        }
    }
}

/// A take that updated, or initialised, an item's memory state.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Review {
    pub take_id: i64,
    pub at: DateTime<Utc>,
    pub day: NaiveDate,
    pub rating: Rating,
}

/// The repair mini-block offered after a lapse, for the rest of its day.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Repair {
    /// The step to practise next.
    pub step: Step,
    /// The lapsed cold review.
    pub take_id: i64,
    pub day: NaiveDate,
}

/// The latest take that played part of an item's material without playing
/// the item or one of its variants, and passed at full tempo in both hands,
/// unguided: a chain's take crediting its segments, a segment's crediting
/// its chain.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Credit {
    pub take_id: i64,
    /// The item that was played.
    pub via: i64,
    pub at: DateTime<Utc>,
    pub day: NaiveDate,
    /// The share of this item's material it played, from 0 to 1.
    pub share: f64,
    pub rating: Option<Rating>,
}

/// One base item (a segment or a chain) as the log leaves it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ItemState {
    pub id: i64,
    pub kind: ItemKind,
    /// The score revision of its piece.
    pub piece: String,
    pub archived: bool,
    /// The unfolded measures it covers: its place in the score.
    pub bars: Bars,
    /// The written measures it plays, ascending, each once; empty if not
    /// known.
    #[serde(default)]
    pub written: Vec<usize>,
    pub regime: Regime,
    /// In acquisition, the ladder step to practise.
    pub step: Option<Step>,
    /// In retention, the FSRS memory state.
    pub memory: Option<Memory>,
    /// The review that last set `memory`.
    pub last_review: Option<Review>,
    /// Reviews that set `memory`, the first included.
    pub reviews: u32,
    /// Retention reviews graded `Again`.
    pub lapses: u32,
    /// In acquisition, the practice days with a clean, unguided take of the
    /// segment itself.
    pub clean_days: Vec<NaiveDate>,
    /// When it entered retention.
    pub graduated_on: Option<NaiveDate>,
    /// Whether Auto schedule may offer it: always for a segment; for a
    /// chain, once its parts that are not archived have graduated, or once
    /// it has a memory state.
    pub unlocked: bool,
    /// After a lapse today, where its repair stands.
    pub repair: Option<Repair>,
    /// An `Again` at 60 % suggests wait mode, until a completed wait-mode
    /// pass or a timed pass.
    pub wait_suggested: bool,
    /// Takes of it or its variants that played some of it.
    pub takes: u32,
    /// The latest of those takes.
    pub last_played: Option<DateTime<Utc>>,
    /// The practice day of that take.
    pub last_day: Option<NaiveDate>,
    /// The practice day of the first take of it or its variants: when it
    /// was started.
    pub started_on: Option<NaiveDate>,
    /// The practice day it first entered acquisition (`None` if it passed
    /// its cold probe straight into retention, or is still unseen).
    #[serde(default)]
    pub acquired_on: Option<NaiveDate>,
    /// How long a timed take of it lasts at full tempo, in seconds: the mean
    /// of its timed takes and its variants' played to the end, each scaled
    /// to full tempo.
    pub take_secs: Option<f64>,
    /// The last pass, at full tempo in both hands and unguided, of another
    /// item that played some of this one's material.
    pub last_credit: Option<Credit>,
    /// Whether any of its material was played today, directly or as part
    /// of another item: if so, a take of it today cannot be a cold review.
    pub played_today: bool,
}

/// Where an item stands, for the repertoire's health.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Health {
    NotStarted,
    Learning,
    Solid,
    NeedsRefresh,
}

/// How many items stand where.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "Health"))]
pub struct HealthSummary {
    pub not_started: usize,
    pub learning: usize,
    pub solid: usize,
    pub needs_refresh: usize,
}

impl HealthSummary {
    fn add(&mut self, h: Health) {
        match h {
            Health::NotStarted => self.not_started += 1,
            Health::Learning => self.learning += 1,
            Health::Solid => self.solid += 1,
            Health::NeedsRefresh => self.needs_refresh += 1,
        }
    }
}

impl ItemState {
    fn new(def: &ItemDef) -> ItemState {
        ItemState {
            id: def.id,
            kind: def.kind,
            piece: def.piece.clone(),
            archived: def.archived,
            bars: def.bars,
            written: def.written.clone(),
            regime: Regime::Unseen,
            step: None,
            memory: None,
            last_review: None,
            reviews: 0,
            lapses: 0,
            clean_days: Vec::new(),
            graduated_on: None,
            unlocked: def.kind == ItemKind::Segment,
            repair: None,
            wait_suggested: false,
            takes: 0,
            last_played: None,
            last_day: None,
            started_on: None,
            acquired_on: None,
            take_secs: None,
            last_credit: None,
            played_today: false,
        }
    }

    /// Whether a segment has graduated, or a chain has been reviewed: it is
    /// in retention.
    pub fn graduated(&self) -> bool {
        self.regime == Regime::Retention
    }

    /// Whether it graduated on a warm take and has had no cold review
    /// since: in retention, with no memory state yet. Its first cold review
    /// initialises FSRS.
    pub fn awaiting_first_review(&self) -> bool {
        self.regime == Regime::Retention && self.memory.is_none()
    }

    /// When the first cold review of an item [awaiting
    /// one](Self::awaiting_first_review) falls due: the practice day
    /// [`FIRST_REVIEW_AFTER_DAYS`] after it graduated.
    pub fn first_review_due(&self) -> Option<NaiveDate> {
        if !self.awaiting_first_review() {
            return None;
        }
        Some(self.graduated_on? + Duration::days(FIRST_REVIEW_AFTER_DAYS))
    }

    /// Whether a segment waits for its cold probe.
    pub fn probe_pending(&self) -> bool {
        self.kind == ItemKind::Segment && self.regime == Regime::Unseen
    }

    /// Whether a take of the item itself would count as a cold review now
    /// (if played unguided, in cold mode, and graded): none of its material
    /// has been played today.
    pub fn cold_review_available(&self) -> bool {
        !self.played_today
    }

    /// The probability of recalling it at `at`, from its memory state and
    /// the time since its last review: continuous, so a gap of any length
    /// is handled the same way.
    pub fn retrievability(&self, at: DateTime<Utc>) -> Option<f64> {
        let (memory, last) = (self.memory?, self.last_review?);
        let days = ((at - last.at).num_seconds().max(0) as f32) / 86_400.0;
        Some(fsrs::current_retrievability(memory.into(), days, fsrs::FSRS6_DEFAULT_DECAY) as f64)
    }

    /// The memory state a cold review graded `rating` would leave at `at`
    /// (in practice days since the last review): what the planner weighs
    /// as the expected stability gain. For an item without a memory state,
    /// the state that review would start.
    pub fn next_memory(&self, rating: Rating, at: At) -> Option<Memory> {
        let days = self
            .last_review
            .map(|r| (at.today - r.day).num_days().max(0) as u32)
            .unwrap_or(0);
        let next = FSRS::default()
            .next_states(self.memory.map(Into::into), DESIRED_RETENTION, days)
            .ok()?;
        Some(rated(next, rating).memory.into())
    }

    /// Where it stands at `at`: in retention, solid while its
    /// retrievability is at least [`DESIRED_RETENTION`]; awaiting its first
    /// cold review, solid until that review falls due.
    pub fn health(&self, at: At) -> Health {
        if let Some(due) = self.first_review_due() {
            return if at.today < due {
                Health::Solid
            } else {
                Health::NeedsRefresh
            };
        }
        match self.regime {
            Regime::Unseen => Health::NotStarted,
            Regime::Acquisition => Health::Learning,
            Regime::Retention => match self.retrievability(at.now) {
                Some(r) if r >= DESIRED_RETENTION as f64 => Health::Solid,
                _ => Health::NeedsRefresh,
            },
        }
    }
}

/// The learning state of a whole log at one time.
#[derive(Clone, Debug, PartialEq)]
pub struct Learner {
    at: At,
    items: BTreeMap<i64, ItemState>,
    ladders: BTreeMap<i64, Ladder>,
    /// Each variant's base item and step.
    variants: BTreeMap<i64, (i64, Step)>,
    /// The variant to play for each step of each base item: those that
    /// are not archived, the first defined where two share a step.
    playable: BTreeMap<(i64, Step), i64>,
    pieces: BTreeMap<String, PieceStatus>,
    piece_order: BTreeMap<String, usize>,
    minutes: BTreeMap<NaiveDate, f64>,
}

impl Learner {
    /// When it was rebuilt at.
    pub fn at(&self) -> At {
        self.at
    }

    /// A base item: a segment or a chain, archived ones included.
    pub fn item(&self, id: i64) -> Option<&ItemState> {
        self.items.get(&id)
    }

    /// Every base item, by id.
    pub fn items(&self) -> impl Iterator<Item = &ItemState> {
        self.items.values()
    }

    /// The base item an item is or belongs to, and its step: a base item is
    /// its own, at [`Step::TOP`].
    pub fn base_of(&self, item_id: i64) -> Option<(i64, Step)> {
        if self.items.contains_key(&item_id) {
            return Some((item_id, Step::TOP));
        }
        self.variants.get(&item_id).copied()
    }

    /// A segment's ladder: the steps it has variants for that are not
    /// archived.
    pub fn ladder(&self, segment: i64) -> Option<&Ladder> {
        self.ladders.get(&segment)
    }

    /// The item to play for `step` of `base`: the base itself at the top.
    pub fn variant(&self, base: i64, step: Step) -> Option<i64> {
        if step == Step::TOP && self.items.contains_key(&base) {
            return Some(base);
        }
        self.playable.get(&(base, step)).copied()
    }

    /// A piece's practice status; paused unless set.
    pub fn piece_status(&self, piece: &str) -> PieceStatus {
        self.pieces.get(piece).copied().unwrap_or_default()
    }

    /// A piece's position in library order (as added), or `usize::MAX` if
    /// not listed in [`Input::piece_order`].
    pub fn piece_order(&self, piece: &str) -> usize {
        self.piece_order.get(piece).copied().unwrap_or(usize::MAX)
    }

    /// The health of the items Auto schedule looks after: those that are
    /// not archived, of pieces that are not paused.
    pub fn health(&self) -> HealthSummary {
        self.summary(|i| self.piece_status(&i.piece) != PieceStatus::Paused)
    }

    /// The health of one piece's items that are not archived, whatever its
    /// status.
    pub fn piece_health(&self, piece: &str) -> HealthSummary {
        self.summary(|i| i.piece == piece)
    }

    fn summary(&self, keep: impl Fn(&ItemState) -> bool) -> HealthSummary {
        let mut out = HealthSummary::default();
        for i in self.items.values().filter(|i| !i.archived && keep(i)) {
            out.add(i.health(self.at));
        }
        out
    }

    /// Minutes of takes recorded on each practice day, of every item.
    pub fn minutes_by_day(&self) -> &BTreeMap<NaiveDate, f64> {
        &self.minutes
    }

    /// Minutes of takes in the seven practice days ending today.
    pub fn weekly_minutes(&self) -> f64 {
        let from = self.at.today - Duration::days(6);
        self.minutes
            .range(from..=self.at.today)
            .map(|(_, m)| m)
            .sum()
    }
}

// ---------------------------------------------------------------- rebuild

/// What the rebuild tracks beside an item's public state.
#[derive(Default)]
struct Scratch {
    /// The failing hand of the last graded take of the segment itself, if
    /// it was an `Again` with errors in one hand: a second in a row makes
    /// the hand's repair step worth offering.
    top_again_hand: Option<Hand>,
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

fn rated(next: fsrs::NextStates, rating: Rating) -> fsrs::ItemState {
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

#[cfg(test)]
mod tests;
