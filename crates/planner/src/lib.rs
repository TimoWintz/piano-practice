//! The Auto-schedule planner (docs/DESIGN.md, Scheduling and irregular
//! practice; Session shape): it fills the time the player has today, one
//! step at a time, from the [`learner`]'s state.
//!
//! A [`Session`] never locks a queue. After every take the caller records it
//! ([`Session::record`]), rebuilds the learner, and asks for the next step
//! ([`Session::next`]), which looks again at the whole repertoire and the
//! time left. The planner reads no clock and no database: time comes from
//! [`learner::Learner::at`], so a session is deterministic, and replays
//! the same way from the same log.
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

mod scoring;
mod select;
mod session;
mod step;
pub mod tuning;

pub use session::{End, Played, Session};
pub use step::{Kind, Phase, PlanStep};
