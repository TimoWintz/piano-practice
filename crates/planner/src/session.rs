//! One session: its budget, the steps and takes played in it, its current
//! block, and the escape hatches the player has.

use crate::scoring::{acquisition, probe};
use crate::step::{off_plan, Kind, Phase, PlanStep};
use crate::tuning::*;
use chrono::{DateTime, NaiveDate, Utc};
use domain::PieceStatus;
use eval::Rating;
use learner::{share_bars, Bars, ItemState, Learner, Regime, Step};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Why a session ended: what [`Session::next`] returning `None` means.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "SessionEnd"))]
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
pub(crate) struct Block {
    pub(crate) base: i64,
    piece: String,
    pub(crate) kind: Kind,
    pub(crate) phase: Phase,
    /// The step it started at: gaining a step ends it.
    pub(crate) start: Step,
    /// A step or variant the player picked for this block.
    pub(crate) chosen: Option<Step>,
    pub(crate) takes: u32,
    pub(crate) agains_in_row: u32,
}

/// A block played, for rotation and interleaving.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Done {
    pub(crate) base: i64,
    pub(crate) piece: String,
    pub(crate) kind: Kind,
}

/// One Auto-schedule session: the time budget and what has been played.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub(crate) budget_secs: f64,
    started: DateTime<Utc>,
    pub(crate) block: Option<Block>,
    pub(crate) done: Vec<Done>,
    /// Base items skipped for today (`Next item`), this session's and those
    /// carried in ([`Session::with_skipped`]).
    pub(crate) skipped: BTreeSet<i64>,
    /// The closer has been offered: the session ends after it.
    pub(crate) closed: bool,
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
    pub(crate) fn today(&self, l: &Learner) -> NaiveDate {
        self.day.unwrap_or(l.at().today)
    }

    /// Whether bars of `item` were played in this session.
    pub(crate) fn exposed(&self, item: &ItemState) -> bool {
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
}
