//! What the planner offers: a step to play, what kind it is, where it sits
//! in the session arc, and how long a take of it lasts.

use crate::tuning::*;
use learner::{ItemKind, ItemState, Step};
use serde::{Deserialize, Serialize};

/// What a step asks the player to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "StepKind"))]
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
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "StepPhase"))]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Opener,
    Core,
    Closer,
    /// An optional extra the player picked after the session ran dry
    /// ([`Session::extras`](crate::Session::extras)).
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

/// What a take played off the plan was, from its item as the take left
/// it: so not from its regime or repair alone, which the take itself may
/// have changed (a clean probe graduates its segment, a lapsed review
/// starts a repair).
pub(crate) fn off_plan(item: &ItemState, step: Step, cold_review: bool) -> Kind {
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

pub(crate) fn max_takes(kind: Kind) -> u32 {
    match kind {
        Kind::Acquisition | Kind::Repair => MAX_BLOCK_TAKES,
        _ => 1,
    }
}

pub(crate) fn label(kind: Kind) -> &'static str {
    match kind {
        Kind::ColdReview => "Cold review",
        Kind::Probe => "New segment",
        Kind::Acquisition => "Acquisition",
        Kind::Repair => "Repair",
        Kind::PlayThrough => "Play-through",
    }
}

/// Seconds one take of `step` of `item` is expected to last, its report
/// included.
pub(crate) fn take_secs(item: &ItemState, step: Step, wait: bool) -> f64 {
    let full = item
        .take_secs
        .unwrap_or(item.bars.measures() as f64 * DEFAULT_SECS_PER_MEASURE);
    let mut secs = full * 100.0 / step.tempo_percent.max(1) as f64;
    if wait {
        secs *= WAIT_MODE_SLOWDOWN;
    }
    secs + TAKE_OVERHEAD_SECS
}
