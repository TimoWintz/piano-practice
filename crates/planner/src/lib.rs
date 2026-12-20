//! The Auto-schedule planner (docs/DESIGN.md, Scheduling and irregular
//! practice; Session shape): it fills the time the player has today, one
//! step at a time, from the [`learner`]'s state.
//!
//! A [`Session`] never locks a queue. After every take the caller records it
//! ([`Session::record`]), rebuilds the learner, and asks for the next step
//! ([`Session::next`]), which looks again at the whole repertoire and the
//! time left. The planner reads no clock and no database: time comes from
//! [`Learner::at`], so a session is deterministic, and replays the same
//! way from the same log.
//!
//! # The session arc
//!
//! 1. **Opener.** The first step is a cold review of the best-known item
//!    due one (the highest retrievability), for a confident start.
//! 2. **Core.** Cold reviews, repair mini-blocks and acquisition
//!    mini-blocks (and brand-new segments' cold probes), ranked by benefit
//!    per minute, until the last [`tuning::CLOSER_WINDOW_SECS`].
//! 3. **Closer.** A play-through of a graduated piece (or segment), played
//!    warm with the normal report, if one fits.
//!
//! A library with nothing graduated has no opener and no closer: the core
//! fills the time. The core leaves the preferred closer's length free (at
//! most [`tuning::CLOSER_MAX_SHARE`] of the budget). When [`Session::next`]
//! returns `None`, [`Session::ended`] says why ([`End`]).
//!
//! A session that runs dry with time left ([`End::NothingToOffer`]) offers
//! optional extras ([`Session::extras`]): a play-through, more warm
//! practice on segments in acquisition, or one more new segment beyond the
//! daily caps. They are never cold reviews, and never start on their own:
//! the player picks one ([`Session::pick`]), and it runs like any step.
//!
//! `Next item` skips an item for the practice day. The planner keeps no
//! state between sessions: the caller persists the day's skips
//! ([`Session::skipped`]) and passes them to every session it starts that
//! day ([`Session::with_skipped`]).
//!
//! # Ranking
//!
//! Only pieces that are `Active` (new segments, acquisition and reviews) or
//! `Maintaining` (reviews, and the repair a lapse calls for) are planned.
//!
//! - A cold review's benefit is `FORGET_WEIGHT · (1 − R) + GAIN_WEIGHT · R ·
//!   ln(S_good / S)`: the chance it has been forgotten, and the stability a
//!   clean review would add. Recent indirect credit (a clean play of the
//!   whole piece covering a segment, or the reverse) lowers it, without
//!   touching the item's FSRS history. A segment that graduated on a warm
//!   take gets its first cold review the next practice day, and a chain
//!   just unlocked its first.
//! - Cold reviews never overlap: of items sharing bars (a segment and its
//!   whole-piece chain) only the one ranked higher is offered for a cold
//!   review today, and a warm step on bars a wanted cold review covers
//!   waits until that review has been played. Nothing played in the
//!   session is offered cold again in it, whatever the learner says (a
//!   preview that records steps without takes, a session crossing the
//!   day boundary). A whole piece's review is worth its own benefit plus
//!   that of the segments due with it (it covers them), and its first
//!   review, once unlocked, comes before theirs.
//! - The session's practice day is fixed at its first step: the caps on
//!   new material and the first review after graduating hold for that
//!   day even past 4 a.m.
//! - Acquisition and repair run as mini-blocks of up to
//!   [`tuning::MAX_BLOCK_TAKES`] takes, ending early on one ladder step
//!   gained or [`tuning::MAX_AGAINS_IN_ROW`] `Again`s in a row; then the
//!   planner rotates to another item, preferably of another piece.
//! - New segments start in score order, at most
//!   [`tuning::NEW_PER_PIECE_PER_DAY`] entering acquisition a day in each
//!   Active piece and [`tuning::NEW_PER_DAY`] in all (cold probes passed
//!   `Good`/`Easy` on the first go enter retention directly and do not count
//!   against the daily cap), and none while [`tuning::MAX_ACQUIRING`]
//!   segments are being learnt. New segments come from already-open Active
//!   pieces first (closest to finishing, then library order), and a
//!   brand-new Active piece is only opened once open pieces have no unseen
//!   segments or unfinished acquisition work left for today.

pub mod tuning;

use chrono::{DateTime, NaiveDate, Utc};
use eval::Rating;
use learner::{share_bars, Bars, ItemKind, ItemState, Learner, Regime, Step};
use score::Hands;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use store::PieceStatus;
use tuning::*;

/// What a step asks the player to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// One cold pass of a Retention item: its FSRS review.
    ColdReview,
    /// One cold pass of a brand-new segment, both hands at full tempo: where
    /// it enters (docs/DESIGN.md, Starting a new segment).
    Probe,
    /// A mini-block on the acquisition ladder.
    Acquisition,
    /// A mini-block repairing today's lapse.
    Repair,
    /// The closing play-through: warm, graded, with its report.
    PlayThrough,
}

/// Where a step sits in the session arc.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Opener,
    Core,
    Closer,
    /// An optional extra the player picked after the session ran dry
    /// ([`Session::extras`]).
    Extra,
}

/// The next thing to play.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlanStep {
    /// The item to play: the segment or chain itself, or a hand or tempo
    /// variant of it.
    pub item_id: i64,
    /// The segment or chain it belongs to.
    pub base_id: i64,
    /// The score revision of its piece.
    pub piece: String,
    /// Its hands and tempo share.
    pub step: Step,
    pub kind: Kind,
    pub phase: Phase,
    /// Play it as a cold review: unguided, keep-going, feedback after. True
    /// for cold reviews and probes.
    pub cold: bool,
    /// Whether the metronome starts on: for steps below full tempo or with
    /// one hand, never for cold passes or a play-through. Always
    /// toggleable.
    pub metronome: bool,
    /// Whether wait mode is suggested.
    pub wait_mode: bool,
    /// The seconds one take is expected to last, its report included.
    pub take_secs: f64,
    /// The seconds the step is expected to last: one take, or what is left
    /// of the mini-block.
    pub est_secs: f64,
    /// Why it was chosen now, for the player.
    pub reason: String,
}

/// Why a session ended: what [`Session::next`] returning `None` means.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    /// The time budget is spent: too little is left for anything on
    /// offer.
    BudgetSpent,
    /// The play-through closer was the last step.
    Closed,
    /// Time is left, but nothing is worth offering: nothing due, nothing
    /// to learn in Active pieces (or too little time for what is). If the
    /// session ran dry this way, [`Session::extras`] lists what the player
    /// may still pick. A closer offered because the core ran dry ends the
    /// session this way too, not as [`End::Closed`].
    NothingToOffer,
}

/// A take of the session, as the planner needs it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Played {
    /// The item played (a base item or a variant).
    pub item_id: i64,
    /// `None` when ungraded (a wait-mode pass, a capture failure).
    pub rating: Option<Rating>,
    /// Whether it counted as the day's cold review of its item.
    pub cold_review: bool,
}

/// The mini-block (or single pass) under way.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Block {
    base: i64,
    piece: String,
    kind: Kind,
    phase: Phase,
    /// The step it started at: gaining a step ends it.
    start: Step,
    /// A step or variant the player picked for this block.
    chosen: Option<Step>,
    takes: u32,
    agains_in_row: u32,
}

/// A block played, for rotation and interleaving.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Done {
    base: i64,
    piece: String,
    kind: Kind,
}

/// One Auto-schedule session: the time budget and what has been played.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    budget_secs: f64,
    started: DateTime<Utc>,
    block: Option<Block>,
    done: Vec<Done>,
    /// Base items skipped for today (`Next item`), this session's and those
    /// carried in ([`Session::with_skipped`]).
    skipped: BTreeSet<i64>,
    /// The closer has been offered: the session ends after it.
    closed: bool,
    /// The core ran out of material before the budget was spent.
    ran_dry: bool,
    /// The practice day the session belongs to, fixed at its first step,
    /// so a session crossing the day boundary keeps its caps and its cold
    /// reviews.
    day: Option<NaiveDate>,
    /// The bars played in the session: never offered cold again in it,
    /// whatever the learner passed in says.
    played: Vec<Exposure>,
    ended: Option<End>,
}

/// Bars played in the session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Exposure {
    base: i64,
    piece: String,
    bars: Bars,
    /// Its written measures (sessions saved before they were kept have
    /// none, and fall back on `bars`).
    #[serde(default)]
    written: Vec<usize>,
}

/// A step the planner could offer.
#[derive(Clone, Debug)]
struct Candidate {
    base: i64,
    piece: String,
    bars: Bars,
    written: Vec<usize>,
    kind: Kind,
    step: Step,
    wait: bool,
    benefit: f64,
    take_secs: f64,
    est_secs: f64,
    retrievability: Option<f64>,
    reason: String,
}

impl Candidate {
    fn cold(&self) -> bool {
        matches!(self.kind, Kind::ColdReview | Kind::Probe)
    }

    fn per_minute(&self) -> f64 {
        self.benefit / (self.est_secs / 60.0).max(1e-6)
    }

    /// Whether it shares bars with `other`, an item of the same piece: the
    /// same written bars, so two passes of a repeat overlap.
    fn overlaps(&self, other: &Candidate) -> bool {
        self.base != other.base
            && self.piece == other.piece
            && share_bars(self.bars, &self.written, other.bars, &other.written)
    }
}

impl Session {
    /// A session of `budget_minutes`, starting at `started`.
    pub fn new(budget_minutes: f64, started: DateTime<Utc>) -> Session {
        Session {
            budget_secs: budget_minutes * 60.0,
            started,
            block: None,
            done: Vec::new(),
            skipped: BTreeSet::new(),
            closed: false,
            ran_dry: false,
            day: None,
            played: Vec::new(),
            ended: None,
        }
    }

    /// The items skipped for today in earlier sessions of the same practice
    /// day. `Next item` skips an item for the rest of the practice day, but
    /// the planner keeps no state between sessions: the caller must persist
    /// the day's skips ([`Session::skipped`]) and pass them in here to every
    /// session it starts that practice day.
    pub fn with_skipped(mut self, items: impl IntoIterator<Item = i64>) -> Session {
        self.skipped.extend(items);
        self
    }

    /// The base items skipped for today: those passed in
    /// ([`Session::with_skipped`]) and those skipped in this session. The
    /// caller persists them for the rest of the practice day.
    pub fn skipped(&self) -> &BTreeSet<i64> {
        &self.skipped
    }

    /// Why the session ended, once [`Session::next`] has returned `None`.
    pub fn ended(&self) -> Option<End> {
        self.ended
    }

    /// The practice day the session plans for: the learner's at its first
    /// step, kept for the whole session.
    fn today(&self, l: &Learner) -> NaiveDate {
        self.day.unwrap_or(l.at().today)
    }

    /// Whether bars of `item` were played in this session.
    fn exposed(&self, item: &ItemState) -> bool {
        self.played.iter().any(|p| {
            p.base == item.id
                || (p.piece == item.piece
                    && share_bars(p.bars, &p.written, item.bars, &item.written))
        })
    }

    /// Seconds of the budget left at `now`.
    pub fn remaining_secs(&self, now: DateTime<Utc>) -> f64 {
        let spent = (now - self.started).num_milliseconds().max(0) as f64 / 1000.0;
        (self.budget_secs - spent).max(0.0)
    }

    /// The next step, from the learner rebuilt after the latest take (its
    /// [`Learner::at`] is the time now), or `None` when the session is
    /// over. Asking again before recording a take gives the same step.
    pub fn next(&mut self, l: &Learner) -> Option<PlanStep> {
        self.day.get_or_insert(l.at().today);
        let remaining = self.remaining_secs(l.at().now);
        if let Some(b) = self.block.clone() {
            if let Some(c) = self.continue_block(l, &b, remaining) {
                return Some(self.offer(l, &c, b.phase));
            }
            self.finish_block();
        }
        let end = if self.closed && !self.ran_dry {
            Some(End::Closed)
        } else if remaining < MIN_STEP_SECS {
            Some(End::BudgetSpent)
        } else if self.ran_dry {
            // Run dry (perhaps closing early, for want of anything else):
            // from here on the player picks extras, nothing starts on its
            // own.
            Some(End::NothingToOffer)
        } else {
            None
        };
        if end.is_some() {
            self.ended = end;
            return None;
        }
        let Some((c, phase, dry)) = self.choose(l, remaining) else {
            // Something to offer that no longer fits, or nothing at all.
            self.ended = Some(if self.candidates(l).is_empty() {
                self.ran_dry = true;
                End::NothingToOffer
            } else {
                End::BudgetSpent
            });
            return None;
        };
        self.ran_dry |= dry;
        self.ended = None;
        self.closed |= phase == Phase::Closer;
        self.block = Some(Block {
            base: c.base,
            piece: c.piece.clone(),
            kind: c.kind,
            phase,
            start: c.step,
            chosen: None,
            takes: 0,
            agains_in_row: 0,
        });
        Some(self.offer(l, &c, phase))
    }

    /// Record a take played in the session: of the step offered, or of
    /// anything else the player chose to play.
    /// `l` may already hold the take, as it does once the take is saved.
    pub fn record(&mut self, l: &Learner, played: Played) {
        let Some((base, step)) = l.base_of(played.item_id) else {
            return;
        };
        if let Some(item) = l.item(base) {
            self.played.push(Exposure {
                base,
                piece: item.piece.clone(),
                bars: item.bars,
                written: item.written.clone(),
            });
        }
        match self.block.as_mut() {
            Some(b) if b.base == base => {
                b.takes += 1;
                match played.rating {
                    Some(Rating::Again) => b.agains_in_row += 1,
                    Some(_) => b.agains_in_row = 0,
                    None => {}
                }
            }
            _ => {
                // Off the plan: whatever was under way is over.
                self.finish_block();
                if let Some(item) = l.item(base) {
                    self.done.push(Done {
                        base,
                        piece: item.piece.clone(),
                        kind: off_plan(item, step, played.cold_review),
                    });
                }
            }
        }
    }

    /// Optional extras the player may pick once the session has run dry
    /// ([`End::NothingToOffer`]) with time left: never offered on their
    /// own, and never a cold review. In order:
    ///
    /// - a play-through (the closer's candidate);
    /// - more warm practice on each segment in acquisition;
    /// - one more new segment beyond the daily caps, the next in score
    ///   order of an Active piece.
    ///
    /// Empty otherwise. Start one with [`Session::pick`].
    pub fn extras(&self, l: &Learner) -> Vec<PlanStep> {
        let remaining = self.remaining_secs(l.at().now);
        if self.ended != Some(End::NothingToOffer) || remaining < MIN_STEP_SECS {
            return Vec::new();
        }
        let today = self.today(l);
        let mut out = Vec::new();
        out.extend(self.closer(l, remaining, &[]));
        out.extend(
            l.items()
                .filter(|i| {
                    self.schedulable(l, i)
                        && i.regime == Regime::Acquisition
                        && l.piece_status(&i.piece) == PieceStatus::Active
                })
                .filter_map(|i| acquisition(l, today, i, None)),
        );
        if let Some(item) = self.next_new(l, false).and_then(|id| l.item(id)) {
            let p = if self.exposed(item) {
                None
            } else {
                probe(item)
            };
            out.extend(p.or_else(|| acquisition(l, today, item, None)));
        }
        out.iter()
            .filter(|c| c.take_secs <= remaining && c.kind != Kind::ColdReview)
            .map(|c| self.offer(l, c, Phase::Extra))
            .collect()
    }

    /// Start an extra from [`Session::extras`]: it then runs like any step
    /// (a mini-block included), through [`Session::next`] and
    /// [`Session::record`]. When it is over, `next` returns `None` again
    /// and [`Session::extras`] offers what is left. Returns the step to
    /// play, or `None` if `extra` is not on offer now.
    pub fn pick(&mut self, l: &Learner, extra: &PlanStep) -> Option<PlanStep> {
        let offered = self.extras(l);
        let step = offered
            .into_iter()
            .find(|s| s.base_id == extra.base_id && s.kind == extra.kind)?;
        let item = l.item(step.base_id)?;
        self.closed |= step.kind == Kind::PlayThrough;
        self.ended = None;
        self.block = Some(Block {
            base: step.base_id,
            piece: item.piece.clone(),
            kind: step.kind,
            phase: Phase::Extra,
            start: step.step,
            chosen: None,
            takes: 0,
            agains_in_row: 0,
        });
        Some(step)
    }

    /// `Next item`: skip an item (or the item a variant belongs to) for
    /// today, ending its block if it is under way. It stays out of this
    /// session; for the rest of the practice day, the caller persists
    /// [`Session::skipped`] and passes it to each later session that day
    /// ([`Session::with_skipped`]).
    pub fn skip(&mut self, l: &Learner, item_id: i64) {
        let Some((base, _)) = l.base_of(item_id) else {
            return;
        };
        self.skipped.insert(base);
        if self.block.as_ref().is_some_and(|b| b.base == base) {
            self.finish_block();
        }
    }

    /// Play `step` (a hand or tempo variant) for the rest of the current
    /// acquisition or repair block, or instead of a new segment's probe
    /// (which then becomes an acquisition block). Returns the step now
    /// offered, or `None` when there is no such block or the segment has
    /// no such step.
    pub fn choose_step(&mut self, l: &Learner, step: Step) -> Option<Step> {
        let b = self.block.as_mut()?;
        if !matches!(b.kind, Kind::Acquisition | Kind::Repair | Kind::Probe) {
            return None;
        }
        let ladder = l.ladder(b.base)?;
        if !ladder.has(step) {
            return None;
        }
        if b.kind == Kind::Probe {
            b.kind = Kind::Acquisition;
            b.start = ladder.bottom();
        }
        b.chosen = Some(step);
        Some(step)
    }

    /// Step the current acquisition or repair block one step up its
    /// ladder.
    pub fn step_up(&mut self, l: &Learner) -> Option<Step> {
        let (kind, cur) = self.current_step(l)?;
        if kind == Kind::Probe {
            return None;
        }
        let base = self.block.as_ref()?.base;
        let up = l.ladder(base)?.up(cur);
        self.choose_step(l, up)
    }

    /// Step the current block one step down its ladder (a probe: onto the
    /// bottom of the ladder).
    pub fn step_down(&mut self, l: &Learner) -> Option<Step> {
        let (kind, cur) = self.current_step(l)?;
        let base = self.block.as_ref()?.base;
        let ladder = l.ladder(base)?;
        let down = if kind == Kind::Probe {
            ladder.bottom()
        } else {
            ladder.down(cur)
        };
        self.choose_step(l, down)
    }

    /// Re-plan from the current state after the target tempo changed, a
    /// segment was archived, or a piece's status changed. A step offered
    /// but not yet played is dropped, so the next [`Session::next`] looks at
    /// everything afresh. A mini-block under way goes on (a tempo change is
    /// no reason to leave the segment), re-reading its step and timing from
    /// the learner; it ends on its own if its item was archived or its
    /// piece paused.
    /// A session that ran dry looks again, unless it has closed: the
    /// change may have brought new material.
    pub fn replan(&mut self) {
        if self.block.as_ref().is_some_and(|b| b.takes == 0) {
            self.block = None;
        }
        if !self.closed {
            self.ran_dry = false;
        }
    }

    fn current_step(&self, l: &Learner) -> Option<(Kind, Step)> {
        let b = self.block.as_ref()?;
        let item = l.item(b.base)?;
        let step = match b.kind {
            Kind::Acquisition => b.chosen.or(item.step)?,
            Kind::Repair => b.chosen.or(item.repair.map(|r| r.step))?,
            Kind::Probe => Step::TOP,
            _ => return None,
        };
        Some((b.kind, step))
    }

    fn finish_block(&mut self) {
        if let Some(b) = self.block.take() {
            if b.takes > 0 {
                self.done.push(Done {
                    base: b.base,
                    piece: b.piece,
                    kind: b.kind,
                });
            }
        }
    }

    /// The block's next step, if it goes on.
    fn continue_block(&self, l: &Learner, b: &Block, remaining: f64) -> Option<Candidate> {
        let item = l.item(b.base)?;
        if !self.schedulable(l, item) {
            return None;
        }
        if b.takes >= max_takes(b.kind) || b.agains_in_row >= MAX_AGAINS_IN_ROW {
            return None;
        }
        let today = self.today(l);
        let mut c = match b.kind {
            Kind::Acquisition if item.regime == Regime::Acquisition => {
                acquisition(l, today, item, b.chosen)
            }
            Kind::Acquisition if item.regime == Regime::Unseen && b.takes == 0 => {
                acquisition(l, today, item, b.chosen)
            }
            Kind::Repair => repair(item, b.chosen),
            _ if b.takes > 0 => None,
            Kind::ColdReview | Kind::Probe if self.exposed(item) => None,
            Kind::ColdReview => cold_review(l, today, item),
            Kind::Probe => probe(item),
            Kind::PlayThrough => Some(play_through(item)),
            Kind::Acquisition => None,
        }?;
        if b.takes > 0 {
            // A clean take of the segment itself today is all graduation
            // wants of today.
            if b.kind == Kind::Acquisition && item.clean_days.contains(&today) {
                return None;
            }
            // One ladder step gained ends the block.
            let current = match b.kind {
                Kind::Acquisition => item.step,
                _ => item.repair.map(|r| r.step),
            }?;
            if rank(l, b.base, current) > rank(l, b.base, b.start) {
                return None;
            }
        }
        let room = if matches!(b.phase, Phase::Closer | Phase::Extra) {
            remaining
        } else {
            remaining - self.closer_reserve(l, remaining)
        };
        if c.take_secs > room {
            return None;
        }
        if matches!(b.kind, Kind::Acquisition | Kind::Repair) {
            let left = EXPECTED_BLOCK_TAKES.saturating_sub(b.takes).max(1);
            c.est_secs = c.take_secs * left as f64;
        }
        Some(c)
    }

    fn schedulable(&self, l: &Learner, item: &ItemState) -> bool {
        !item.archived
            && !self.skipped.contains(&item.id)
            && matches!(
                l.piece_status(&item.piece),
                PieceStatus::Active | PieceStatus::Maintaining
            )
    }

    /// The new segment to start, if any: in score order from an already-open
    /// Active piece first (fewest unseen segments left, then library order),
    /// opening a brand-new Active piece in library order only once no open
    /// piece still has unseen segments or unfinished acquisition work for
    /// today. With `caps`, within the daily cap on segments entering
    /// acquisition (clean `Good`/`Easy` cold probes do not count) and the
    /// concurrent acquisition cap; without, one more beyond them (an extra).
    fn next_new(&self, l: &Learner, caps: bool) -> Option<i64> {
        let today = self.today(l);
        let acquiring = |piece: Option<&str>| {
            l.items()
                .filter(|i| {
                    i.regime == Regime::Acquisition
                        && !i.archived
                        && l.piece_status(&i.piece) == PieceStatus::Active
                        && piece.is_none_or(|p| i.piece == p)
                })
                .count()
        };
        let new_today = |piece: Option<&str>| {
            l.items()
                .filter(|i| {
                    i.kind == ItemKind::Segment
                        && !i.archived
                        && i.acquired_on == Some(today)
                        && l.piece_status(&i.piece) == PieceStatus::Active
                        && piece.is_none_or(|p| i.piece == p)
                })
                .count()
        };
        if caps && (acquiring(None) >= MAX_ACQUIRING || new_today(None) >= NEW_PER_DAY) {
            return None;
        }
        let pieces: BTreeSet<&str> = l
            .items()
            .filter(|i| l.piece_status(&i.piece) == PieceStatus::Active)
            .map(|i| i.piece.as_str())
            .collect();
        let is_started = |piece: &str| {
            l.items().any(|i| {
                i.kind == ItemKind::Segment
                    && !i.archived
                    && i.piece == piece
                    && i.regime != Regime::Unseen
            })
        };
        let unseen_count = |piece: &str| {
            l.items()
                .filter(|i| i.piece == piece && i.probe_pending() && self.schedulable(l, i))
                .count()
        };
        let has_unfinished_today = |piece: &str| {
            l.items().any(|i| {
                i.kind == ItemKind::Segment
                    && i.piece == piece
                    && self.schedulable(l, i)
                    && i.regime == Regime::Acquisition
                    && !i.clean_days.contains(&today)
            })
        };

        // 1. Continue already-open pieces that still have unseen segments.
        let from_open = pieces
            .iter()
            .copied()
            .filter(|p| is_started(p))
            .filter(|p| !caps || new_today(Some(p)) < NEW_PER_PIECE_PER_DAY)
            .filter_map(|p| Some((p, self.first_new_of_piece(l, p)?)))
            .min_by_key(|(p, _)| (unseen_count(p), l.piece_order(p), *p))
            .map(|(_, id)| id);
        if from_open.is_some() {
            return from_open;
        }

        // 2. Do not open a brand-new piece while an open piece still has
        //    unseen segments (e.g. capped per piece) or unfinished
        //    acquisition work today.
        if caps
            && pieces.iter().any(|p| {
                is_started(p)
                    && (has_unfinished_today(p) || self.first_new_of_piece(l, p).is_some())
            })
        {
            return None;
        }

        // 3. Open the next unstarted Active piece in library order.
        pieces
            .into_iter()
            .filter(|p| !is_started(p))
            .filter(|p| !caps || new_today(Some(p)) < NEW_PER_PIECE_PER_DAY)
            .filter_map(|p| Some((p, self.first_new_of_piece(l, p)?)))
            .min_by_key(|(p, _)| (l.piece_order(p), *p))
            .map(|(_, id)| id)
    }

    /// Every step the planner could offer now.
    fn candidates(&self, l: &Learner) -> Vec<Candidate> {
        let today = self.today(l);
        let new = self.next_new(l, true);

        let mut out = Vec::new();
        for item in l.items().filter(|i| self.schedulable(l, i)) {
            let active = l.piece_status(&item.piece) == PieceStatus::Active;
            let cold = !self.exposed(item);
            if item.repair.is_some() {
                out.extend(repair(item, None));
            }
            if cold {
                out.extend(cold_review(l, today, item));
            }
            if active && item.regime == Regime::Acquisition {
                out.extend(acquisition(l, today, item, None));
            }
            if new == Some(item.id) {
                let p = if cold { probe(item) } else { None };
                out.extend(p.or_else(|| acquisition(l, today, item, None)));
            }
        }

        // A whole piece's review covers the segments due with it (through
        // indirect credit): it is worth their benefit as well as its own.
        let segments: Vec<Candidate> = out
            .iter()
            .filter(|c| c.kind == Kind::ColdReview)
            .filter(|c| l.item(c.base).is_some_and(|i| i.kind == ItemKind::Segment))
            .cloned()
            .collect();
        for c in out.iter_mut().filter(|c| c.kind == Kind::ColdReview) {
            if l.item(c.base).is_some_and(|i| i.kind == ItemKind::Chain) {
                let covered: Vec<f64> = segments
                    .iter()
                    .filter(|s| s.overlaps(c))
                    .map(|s| s.benefit)
                    .collect();
                if !covered.is_empty() {
                    c.benefit += covered.iter().sum::<f64>();
                    c.reason = format!("{} · covers {} due segments", c.reason, covered.len());
                }
            }
        }
        out
    }

    /// The piece's next segment to start, in score order.
    fn first_new_of_piece(&self, l: &Learner, piece: &str) -> Option<i64> {
        l.items()
            .filter(|i| i.piece == piece && i.probe_pending() && self.schedulable(l, i))
            .min_by_key(|i| (i.bars.start, i.bars.end, i.id))
            .map(|i| i.id)
    }

    /// The next block to start, its phase, and whether the core has run
    /// dry (a closer offered for want of anything else).
    fn choose(&self, l: &Learner, remaining: f64) -> Option<(Candidate, Phase, bool)> {
        let all = self.candidates(l);

        // The cold reviews wanted today: never two sharing bars. A whole
        // piece's first review, once it is unlocked, comes before its
        // segments'; otherwise the best per minute wins.
        let first_of_chain = |c: &Candidate| {
            l.item(c.base)
                .is_some_and(|i| i.kind == ItemKind::Chain && i.regime == Regime::Unseen)
        };
        let mut cold: Vec<&Candidate> = all.iter().filter(|c| c.cold()).collect();
        cold.sort_by(|a, b| {
            first_of_chain(b).cmp(&first_of_chain(a)).then(by_score(
                b.per_minute(),
                a.per_minute(),
                a.base,
                b.base,
            ))
        });
        let mut wanted: Vec<&Candidate> = Vec::new();
        for c in cold {
            if !wanted.iter().any(|w| w.overlaps(c)) {
                wanted.push(c);
            }
        }

        // Opener: the best-known item due a review (one with a memory
        // state, by retrievability; else a first review).
        if self.done.is_empty() {
            let opener = wanted
                .iter()
                .filter(|c| c.kind == Kind::ColdReview && c.est_secs <= remaining)
                .map(|c| (c.retrievability.unwrap_or(-1.0), *c))
                .max_by(|(ra, a), (rb, b)| by_score(*ra, *rb, b.base, a.base));
            if let Some((_, c)) = opener {
                return Some(((*c).clone(), Phase::Opener, false));
            }
        }

        // Closer: once the time left is the closing window, or just what
        // the preferred play-through needs, whichever is more. The core
        // leaves that time free.
        let reserve = self.closer_reserve(l, remaining);
        if remaining <= CLOSER_WINDOW_SECS.max(reserve) {
            if let Some(c) = self.closer(l, remaining, &wanted) {
                return Some((c, Phase::Closer, false));
            }
        }
        let room = remaining - reserve;

        // Core.
        let warm = all
            .iter()
            .filter(|c| !c.cold() && c.take_secs * MIN_BLOCK_TAKES_ROOM as f64 <= room);
        let mut pool: Vec<&Candidate> = wanted
            .iter()
            .copied()
            .filter(|c| c.est_secs <= room)
            .chain(warm)
            .collect();
        let reviews_in_a_row = self
            .done
            .iter()
            .rev()
            .take_while(|d| d.kind == Kind::ColdReview)
            .count();
        if reviews_in_a_row >= MAX_REVIEWS_IN_A_ROW
            && pool
                .iter()
                .any(|c| matches!(c.kind, Kind::Acquisition | Kind::Probe))
        {
            pool.retain(|c| c.kind != Kind::ColdReview);
        }
        let scored = |c: &Candidate| c.per_minute() * self.rotation(c);
        let best = pool
            .iter()
            .copied()
            .max_by(|a, b| by_score(scored(a), scored(b), b.base, a.base));
        let Some(best) = best else {
            return self
                .closer(l, remaining, &wanted)
                .map(|c| (c, Phase::Closer, true));
        };
        // Cold reviews before any warm-up of their bars.
        let first = if best.cold() {
            best
        } else {
            wanted
                .iter()
                .copied()
                .find(|w| w.overlaps(best) && w.est_secs <= room)
                .unwrap_or(best)
        };
        Some((first.clone(), Phase::Core, false))
    }

    /// The seconds the core leaves free for the closer: the length of the
    /// play-through it would offer in the `remaining` seconds, if there is
    /// one and it has not been offered yet. A play-through too long for
    /// what is left reserves nothing, so it cannot crowd out takes that
    /// still fit.
    fn closer_reserve(&self, l: &Learner, remaining: f64) -> f64 {
        if self.closed {
            return 0.0;
        }
        self.closer(l, remaining, &[])
            .map(|c| c.take_secs)
            .unwrap_or(0.0)
    }

    /// How rotation and interleaving scale a candidate's benefit.
    fn rotation(&self, c: &Candidate) -> f64 {
        let mut f = 1.0;
        if matches!(c.kind, Kind::Acquisition | Kind::Repair) {
            let blocks = self
                .done
                .iter()
                .filter(|d| d.base == c.base && matches!(d.kind, Kind::Acquisition | Kind::Repair))
                .count();
            f *= ROTATION_DECAY.powi(blocks as i32);
        }
        if let Some(last) = self.done.last() {
            if last.base == c.base && matches!(last.kind, Kind::Acquisition | Kind::Repair) {
                f *= SAME_ITEM_AGAIN;
            }
            if last.piece == c.piece {
                f *= SAME_PIECE;
            }
        }
        f
    }

    /// The play-through closer: a graduated segment, or a whole piece once
    /// unlocked, taking at most [`CLOSER_MAX_SHARE`] of the budget;
    /// preferring one that warms no bars still wanted for a cold review,
    /// then a whole piece over a segment, then a piece played this session,
    /// then the one played longest ago.
    fn closer(&self, l: &Learner, remaining: f64, wanted: &[&Candidate]) -> Option<Candidate> {
        let played: BTreeSet<&str> = self.done.iter().map(|d| d.piece.as_str()).collect();
        l.items()
            .filter(|i| self.schedulable(l, i) && i.unlocked)
            .filter(|i| i.graduated() || i.kind == ItemKind::Chain)
            .map(play_through)
            .filter(|c| {
                c.take_secs <= remaining && c.take_secs <= CLOSER_MAX_SHARE * self.budget_secs
            })
            .min_by_key(|c| {
                let item = l.item(c.base).expect("candidates are items");
                (
                    wanted.iter().any(|w| w.overlaps(c) || w.base == c.base),
                    item.kind != ItemKind::Chain,
                    !played.contains(c.piece.as_str()),
                    item.last_played,
                    c.base,
                )
            })
    }

    fn offer(&self, l: &Learner, c: &Candidate, phase: Phase) -> PlanStep {
        let b = self.block.as_ref().filter(|b| b.base == c.base);
        let chosen = b.and_then(|b| b.chosen);
        let (step, kind, reason) = match chosen {
            Some(s) => {
                let kind = b.map(|b| b.kind).unwrap_or(c.kind);
                (s, kind, format!("{} · {s} (chosen)", label(kind)))
            }
            None if phase == Phase::Opener => (c.step, c.kind, format!("Opener · {}", c.reason)),
            None if phase == Phase::Extra => (c.step, c.kind, format!("Extra · {}", c.reason)),
            None => (c.step, c.kind, c.reason.clone()),
        };
        // The variant to play: the step's, or the nearest the segment has;
        // the step said is always the one played.
        let (step, item_id) = match l.variant(c.base, step) {
            Some(id) => (step, id),
            None => {
                let resolved = l.ladder(c.base).map(|ld| ld.resolve(step));
                match resolved.and_then(|s| Some((s, l.variant(c.base, s)?))) {
                    Some(found) => found,
                    None => (Step::TOP, c.base),
                }
            }
        };
        let cold = matches!(kind, Kind::ColdReview | Kind::Probe);
        let wait_mode = c.wait && !cold;
        PlanStep {
            item_id,
            base_id: c.base,
            piece: c.piece.clone(),
            step,
            kind,
            phase,
            cold,
            metronome: !cold
                && kind != Kind::PlayThrough
                && !wait_mode
                && (step.tempo_percent < 100 || step.hands != Hands::Both),
            wait_mode,
            take_secs: c.take_secs,
            est_secs: c.est_secs,
            reason,
        }
    }
}

/// What a take played off the plan was, from its item as the take left
/// it: so not from its regime or repair alone, which the take itself may
/// have changed (a clean probe graduates its segment, a lapsed review
/// starts a repair).
fn off_plan(item: &ItemState, step: Step, cold_review: bool) -> Kind {
    if cold_review {
        // A segment's first take, played cold, was its probe.
        if item.kind == ItemKind::Segment && item.takes <= 1 {
            Kind::Probe
        } else {
            Kind::ColdReview
        }
    } else if item.repair.is_some() {
        Kind::Repair
    } else if step == Step::TOP && item.graduated() {
        Kind::PlayThrough
    } else {
        Kind::Acquisition
    }
}

fn max_takes(kind: Kind) -> u32 {
    match kind {
        Kind::Acquisition | Kind::Repair => MAX_BLOCK_TAKES,
        _ => 1,
    }
}

fn label(kind: Kind) -> &'static str {
    match kind {
        Kind::ColdReview => "Cold review",
        Kind::Probe => "New segment",
        Kind::Acquisition => "Acquisition",
        Kind::Repair => "Repair",
        Kind::PlayThrough => "Play-through",
    }
}

/// Order by score, then by the given ids (so ties break the same way every
/// time).
fn by_score(a: f64, b: f64, ida: i64, idb: i64) -> std::cmp::Ordering {
    a.total_cmp(&b).then(ida.cmp(&idb))
}

/// A step's place on a segment's ladder; a repair step sits just below the
/// top.
fn rank(l: &Learner, base: i64, step: Step) -> usize {
    let steps: Vec<Step> = match l.ladder(base) {
        Some(ladder) => ladder.steps().collect(),
        None => vec![Step::TOP],
    };
    match steps.iter().position(|&s| s == step) {
        Some(i) => 2 * i,
        None if step.is_repair() => (2 * steps.len()).saturating_sub(3),
        None => 0,
    }
}

/// Seconds one take of `step` of `item` is expected to last, its report
/// included.
fn take_secs(item: &ItemState, step: Step, wait: bool) -> f64 {
    let full = item
        .take_secs
        .unwrap_or(item.bars.measures() as f64 * DEFAULT_SECS_PER_MEASURE);
    let mut secs = full * 100.0 / step.tempo_percent.max(1) as f64;
    if wait {
        secs *= WAIT_MODE_SLOWDOWN;
    }
    secs + TAKE_OVERHEAD_SECS
}

/// "today", "yesterday", "3 days ago".
fn ago(today: NaiveDate, day: NaiveDate) -> String {
    match (today - day).num_days() {
        i64::MIN..=0 => "today".into(),
        1 => "yesterday".into(),
        n => format!("{n} days ago"),
    }
}

fn single(item: &ItemState, kind: Kind, benefit: f64, reason: String) -> Candidate {
    let secs = take_secs(item, Step::TOP, false);
    Candidate {
        base: item.id,
        piece: item.piece.clone(),
        bars: item.bars,
        written: item.written.clone(),
        kind,
        step: Step::TOP,
        wait: false,
        benefit,
        take_secs: secs,
        est_secs: secs,
        retrievability: None,
        reason,
    }
}

fn block(item: &ItemState, kind: Kind, step: Step, benefit: f64, reason: String) -> Candidate {
    let wait = item.wait_suggested;
    let secs = take_secs(item, step, wait);
    Candidate {
        base: item.id,
        piece: item.piece.clone(),
        bars: item.bars,
        written: item.written.clone(),
        kind,
        step,
        wait,
        benefit,
        take_secs: secs,
        est_secs: secs * EXPECTED_BLOCK_TAKES as f64,
        retrievability: None,
        reason,
    }
}

/// A cold review, if the item wants one today and can have one.
fn cold_review(l: &Learner, today: NaiveDate, item: &ItemState) -> Option<Candidate> {
    let at = l.at();
    if !item.unlocked || !item.cold_review_available() {
        return None;
    }
    if item.kind == ItemKind::Chain && item.regime == Regime::Unseen {
        return Some(single(
            item,
            Kind::ColdReview,
            FIRST_REVIEW_BENEFIT,
            "First review of the whole piece".into(),
        ));
    }
    if let Some(due) = item.first_review_due() {
        if today < due {
            return None;
        }
        let (benefit, note) = credited(l, today, item, FIRST_REVIEW_BENEFIT);
        return Some(single(
            item,
            Kind::ColdReview,
            benefit,
            format!("First review after graduating{note}"),
        ));
    }
    if item.regime != Regime::Retention {
        return None;
    }
    let (memory, last) = (item.memory?, item.last_review?);
    let r = item.retrievability(at.now)?;
    if r >= REVIEW_BELOW_R {
        return None;
    }
    let s = memory.stability.max(1e-3) as f64;
    let gain = item
        .next_memory(Rating::Good, at)
        .map(|m| (m.stability as f64 / s).ln().max(0.0))
        .unwrap_or(0.0);
    let benefit = FORGET_WEIGHT * (1.0 - r) + GAIN_WEIGHT * r * gain;
    let (benefit, note) = credited(l, today, item, benefit);
    let mut c = single(
        item,
        Kind::ColdReview,
        benefit,
        format!("Cold review · last reviewed {}{note}", ago(today, last.day)),
    );
    c.retrievability = Some(r);
    Some(c)
}

/// A review's benefit lowered by fresh indirect credit since its last
/// review, and a note saying so.
fn credited(l: &Learner, today: NaiveDate, item: &ItemState, benefit: f64) -> (f64, String) {
    let Some(c) = item.last_credit else {
        return (benefit, String::new());
    };
    // Only credit since the last review, or (in practice days) since it
    // graduated, counts.
    let old = item.last_review.is_some_and(|r| c.at <= r.at)
        || item.graduated_on.is_some_and(|d| c.day <= d);
    let days = (today - c.day).num_days();
    let clean = matches!(c.rating, Some(Rating::Hard | Rating::Good | Rating::Easy));
    if !clean || days >= CREDIT_DAYS || old {
        return (benefit, String::new());
    }
    let fade = 1.0 - days.max(0) as f64 / CREDIT_DAYS as f64;
    let factor = 1.0 - CREDIT_DISCOUNT * c.share.clamp(0.0, 1.0) * fade;
    let via = match l.base_of(c.via).and_then(|(b, _)| l.item(b)) {
        Some(i) if i.kind == ItemKind::Chain => "in the whole piece",
        _ => "as part of a segment",
    };
    (
        benefit * factor,
        format!(" · played {via} {}", ago(today, c.day)),
    )
}

/// The probe of a new segment, if it can still be played cold today.
fn probe(item: &ItemState) -> Option<Candidate> {
    if !item.probe_pending() || !item.cold_review_available() {
        return None;
    }
    Some(single(
        item,
        Kind::Probe,
        NEW_SEGMENT_BENEFIT,
        "New segment · cold probe".into(),
    ))
}

/// An acquisition mini-block at the item's ladder step (or `chosen`).
fn acquisition(
    l: &Learner,
    today: NaiveDate,
    item: &ItemState,
    chosen: Option<Step>,
) -> Option<Candidate> {
    if item.kind != ItemKind::Segment {
        return None;
    }
    let (step, benefit, reason) = match item.regime {
        Regime::Acquisition => {
            let step = chosen.or(item.step)?;
            let days = item
                .last_day
                .map(|d| (today - d).num_days().clamp(0, STALE_BOOST_MAX_DAYS))
                .unwrap_or(0);
            let mut benefit = ACQUISITION_BENEFIT * (1.0 + STALE_BOOST_PER_DAY * days as f64);
            if item.clean_days.contains(&today) {
                benefit *= CLEAN_TODAY;
            }
            let wait = if item.wait_suggested {
                " · wait mode suggested"
            } else {
                ""
            };
            (step, benefit, format!("Acquisition · {step}{wait}"))
        }
        // A new segment already played today: onto the ladder, warm.
        Regime::Unseen => {
            let step = chosen.unwrap_or(l.ladder(item.id)?.bottom());
            (
                step,
                NEW_SEGMENT_BENEFIT,
                format!("New segment · onto the ladder at {step}"),
            )
        }
        Regime::Retention => return None,
    };
    Some(block(item, Kind::Acquisition, step, benefit, reason))
}

/// Today's repair mini-block after a lapse.
fn repair(item: &ItemState, chosen: Option<Step>) -> Option<Candidate> {
    let step = chosen.or(item.repair.map(|r| r.step))?;
    let reason = match step.hands {
        Hands::Left => "Repair · left-hand slips".to_string(),
        Hands::Right => "Repair · right-hand slips".to_string(),
        Hands::Both => format!("Repair · {step} after a lapse"),
    };
    Some(block(item, Kind::Repair, step, REPAIR_BENEFIT, reason))
}

fn play_through(item: &ItemState) -> Candidate {
    let what = match item.kind {
        ItemKind::Chain => "whole piece",
        ItemKind::Segment => "graduated segment",
    };
    single(
        item,
        Kind::PlayThrough,
        0.0,
        format!("Play-through · {what}"),
    )
}
