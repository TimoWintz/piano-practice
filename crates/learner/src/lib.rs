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
mod model;
mod rebuild;

pub use ladder::{Ladder, Step};
pub use model::*;
pub use rebuild::{rebuild, rebuild_later};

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

#[cfg(test)]
mod tests;
