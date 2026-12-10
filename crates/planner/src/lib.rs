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
//! fills the time. With nothing to offer at all, [`Session::next`] returns
//! `None`.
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
//!   waits until that review has been played.
//! - Acquisition and repair run as mini-blocks of up to
//!   [`tuning::MAX_BLOCK_TAKES`] takes, ending early on one ladder step
//!   gained or [`tuning::MAX_AGAINS_IN_ROW`] `Again`s in a row; then the
//!   planner rotates to another item, preferably of another piece.
//! - New segments start in score order, at most
//!   [`tuning::NEW_PER_PIECE_PER_DAY`] a day in each Active piece, and none
//!   while [`tuning::MAX_ACQUIRING`] segments are being learnt.

pub mod tuning;

use chrono::{DateTime, NaiveDate, Utc};
use eval::Rating;
use learner::{Bars, ItemKind, ItemState, Learner, Regime, Step};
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

/// A take of the session, as the planner needs it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Played {
    /// The item played (a base item or a variant).
    pub item_id: i64,
    /// `None` when ungraded (a wait-mode pass, a capture failure).
    pub rating: Option<Rating>,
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
    /// Base items skipped for today (`Next item`).
    skipped: BTreeSet<i64>,
    /// The closer has been offered: the session ends after it.
    closed: bool,
}

/// A step the planner could offer.
#[derive(Clone, Debug)]
struct Candidate {
    base: i64,
    piece: String,
    bars: Bars,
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

    /// Whether it shares bars with `other`, an item of the same piece.
    fn overlaps(&self, other: &Candidate) -> bool {
        self.base != other.base && self.piece == other.piece && self.bars.overlaps(other.bars)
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
        }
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
        let remaining = self.remaining_secs(l.at().now);
        if let Some(b) = self.block.clone() {
            if let Some(c) = self.continue_block(l, &b, remaining) {
                return Some(self.offer(l, &c, b.phase));
            }
            self.finish_block();
        }
        if self.closed || remaining < MIN_STEP_SECS {
            return None;
        }
        let (c, phase) = self.choose(l, remaining)?;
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
    pub fn record(&mut self, l: &Learner, played: Played) {
        let Some((base, _)) = l.base_of(played.item_id) else {
            return;
        };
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
                        kind: Kind::Acquisition,
                    });
                }
            }
        }
    }

    /// `Next item`: leave an item (or the item a variant belongs to) for
    /// today. Ends its block if it is under way.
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
            let steps: Vec<Step> = ladder.steps().collect();
            let r = rank(l, base, cur);
            steps
                .iter()
                .rev()
                .find(|&&s| rank(l, base, s) < r)
                .copied()
                .unwrap_or(ladder.bottom())
        };
        self.choose_step(l, down)
    }

    /// Re-plan from the current state: drop the step under way (after the
    /// target tempo changed, a segment was archived, or a piece's status
    /// changed). The next [`Session::next`] looks at everything afresh.
    pub fn replan(&mut self) {
        self.finish_block();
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
        let mut c = match b.kind {
            Kind::Acquisition if item.regime == Regime::Acquisition => {
                acquisition(l, item, b.chosen)
            }
            Kind::Acquisition if item.regime == Regime::Unseen && b.takes == 0 => {
                acquisition(l, item, b.chosen)
            }
            Kind::Repair => repair(item, b.chosen),
            _ if b.takes > 0 => None,
            Kind::ColdReview => cold_review(l, item),
            Kind::Probe => probe(item),
            Kind::PlayThrough => Some(play_through(item)),
            Kind::Acquisition => None,
        }?;
        if b.takes > 0 {
            // A clean take of the segment itself today is all graduation
            // wants of today.
            if b.kind == Kind::Acquisition && item.clean_days.contains(&l.at().today) {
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
        if c.take_secs > remaining {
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

    /// Every step the planner could offer now.
    fn candidates(&self, l: &Learner) -> Vec<Candidate> {
        let at = l.at();
        let acquiring = l
            .items()
            .filter(|i| {
                i.regime == Regime::Acquisition
                    && !i.archived
                    && l.piece_status(&i.piece) == PieceStatus::Active
            })
            .count();
        let new_today = |piece: Option<&str>| {
            l.items()
                .filter(|i| {
                    i.kind == ItemKind::Segment
                        && i.started_on == Some(at.today)
                        && l.piece_status(&i.piece) == PieceStatus::Active
                        && piece.is_none_or(|p| i.piece == p)
                })
                .count()
        };
        let may_start = acquiring < MAX_ACQUIRING && new_today(None) < NEW_PER_DAY;

        let mut out = Vec::new();
        for item in l.items().filter(|i| self.schedulable(l, i)) {
            let active = l.piece_status(&item.piece) == PieceStatus::Active;
            if item.repair.is_some() {
                out.extend(repair(item, None));
            }
            out.extend(cold_review(l, item));
            if active && item.regime == Regime::Acquisition {
                out.extend(acquisition(l, item, None));
            }
            if active
                && may_start
                && item.probe_pending()
                && new_today(Some(&item.piece)) < NEW_PER_PIECE_PER_DAY
                && self.first_new_of_piece(l, &item.piece) == Some(item.id)
            {
                out.extend(probe(item).or_else(|| acquisition(l, item, None)));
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

    /// The next block to start, and its phase.
    fn choose(&self, l: &Learner, remaining: f64) -> Option<(Candidate, Phase)> {
        let all = self.candidates(l);

        // The cold reviews wanted today: never two sharing bars.
        let mut cold: Vec<&Candidate> = all.iter().filter(|c| c.cold()).collect();
        cold.sort_by(|a, b| by_score(b.per_minute(), a.per_minute(), a.base, b.base));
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
                return Some(((*c).clone(), Phase::Opener));
            }
        }

        if remaining <= CLOSER_WINDOW_SECS {
            if let Some(c) = self.closer(l, remaining, &wanted) {
                return Some((c, Phase::Closer));
            }
        }

        // Core.
        let warm = all.iter().filter(|c| {
            !c.cold() && c.take_secs * 2.0_f64.min(EXPECTED_BLOCK_TAKES as f64) <= remaining
        });
        let mut pool: Vec<&Candidate> = wanted
            .iter()
            .copied()
            .filter(|c| c.est_secs <= remaining)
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
                .map(|c| (c, Phase::Closer));
        };
        // Cold reviews before any warm-up of their bars.
        let first = if best.cold() {
            best
        } else {
            wanted
                .iter()
                .copied()
                .find(|w| w.overlaps(best) && w.est_secs <= remaining)
                .unwrap_or(best)
        };
        Some((first.clone(), Phase::Core))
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

    /// The play-through closer: preferring one that warms no bars still
    /// wanted for a cold review, then a whole piece over a segment, then a
    /// piece played this session, then the one played longest ago.
    fn closer(&self, l: &Learner, remaining: f64, wanted: &[&Candidate]) -> Option<Candidate> {
        let played: BTreeSet<&str> = self.done.iter().map(|d| d.piece.as_str()).collect();
        l.items()
            .filter(|i| self.schedulable(l, i) && i.graduated() && i.unlocked)
            .map(play_through)
            .filter(|c| c.take_secs <= remaining)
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
            None => (c.step, c.kind, c.reason.clone()),
        };
        let item_id = l
            .variant(c.base, step)
            .or_else(|| l.variant(c.base, l.ladder(c.base)?.resolve(step)))
            .unwrap_or(c.base);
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
fn cold_review(l: &Learner, item: &ItemState) -> Option<Candidate> {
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
        if at.today < due {
            return None;
        }
        let (benefit, note) = credited(l, item, FIRST_REVIEW_BENEFIT);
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
    let (benefit, note) = credited(l, item, benefit);
    let mut c = single(
        item,
        Kind::ColdReview,
        benefit,
        format!(
            "Cold review · last reviewed {}{note}",
            ago(at.today, last.day)
        ),
    );
    c.retrievability = Some(r);
    Some(c)
}

/// A review's benefit lowered by fresh indirect credit since its last
/// review, and a note saying so.
fn credited(l: &Learner, item: &ItemState, benefit: f64) -> (f64, String) {
    let today = l.at().today;
    let Some(c) = item.last_credit else {
        return (benefit, String::new());
    };
    let since = item
        .last_review
        .map(|r| r.at)
        .into_iter()
        .chain(
            item.graduated_on
                .and_then(|d| d.and_hms_opt(0, 0, 0))
                .map(|d| d.and_utc()),
        )
        .max();
    let days = (today - c.day).num_days();
    let clean = matches!(c.rating, Some(Rating::Hard | Rating::Good | Rating::Easy));
    if !clean || days >= CREDIT_DAYS || since.is_some_and(|s| c.at <= s) {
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
fn acquisition(l: &Learner, item: &ItemState, chosen: Option<Step>) -> Option<Candidate> {
    if item.kind != ItemKind::Segment {
        return None;
    }
    let at = l.at();
    let (step, benefit, reason) = match item.regime {
        Regime::Acquisition => {
            let step = chosen.or(item.step)?;
            let days = item
                .last_played
                .map(|p| (at.now - p).num_days().clamp(0, STALE_BOOST_MAX_DAYS))
                .unwrap_or(0);
            let mut benefit = ACQUISITION_BENEFIT * (1.0 + STALE_BOOST_PER_DAY * days as f64);
            if item.clean_days.contains(&at.today) {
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
