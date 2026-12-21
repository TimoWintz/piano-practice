//! The learner's input (the items and takes of the log, as it needs them)
//! and its output (each item's state, and the repertoire's health).

use crate::ladder::{self, Ladder, Step};
use crate::rebuild::rated;
use crate::{DESIRED_RETENTION, FAILING_HAND_SHARE, FIRST_REVIEW_AFTER_DAYS, SEVERE_BELOW};
use chrono::{DateTime, Duration, Local, NaiveDate, Utc};
use domain::{Guidance, IndirectCredit, PieceStatus};
use eval::Rating;
use fsrs::{MemoryState, FSRS};
use score::Hand;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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

    pub(crate) fn outcome(&self) -> Option<ladder::Outcome> {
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
    pub(crate) fn new(def: &ItemDef) -> ItemState {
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
    pub(crate) at: At,
    pub(crate) items: BTreeMap<i64, ItemState>,
    pub(crate) ladders: BTreeMap<i64, Ladder>,
    /// Each variant's base item and step.
    pub(crate) variants: BTreeMap<i64, (i64, Step)>,
    /// The variant to play for each step of each base item: those that
    /// are not archived, the first defined where two share a step.
    pub(crate) playable: BTreeMap<(i64, Step), i64>,
    pub(crate) pieces: BTreeMap<String, PieceStatus>,
    pub(crate) piece_order: BTreeMap<String, usize>,
    pub(crate) minutes: BTreeMap<NaiveDate, f64>,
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
