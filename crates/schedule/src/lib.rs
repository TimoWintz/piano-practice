//! Auto schedule for the apps (docs/DESIGN.md, Two modes; Scheduling and
//! irregular practice): what the desktop app and the CLI need on top of the
//! [`learner`] and the [`planner`].
//!
//! - [`overview`]: the home screen's repertoire health and weekly minutes,
//!   and `piano status`.
//! - [`session`]: one session as the desktop runs it, with its escape
//!   hatches, fed back from the log after every take.
//! - [`skips`]: `Next item` skips an item for the rest of the practice day,
//!   across sessions.
//! - [`preview`]: `piano plan`, what a session would pick and why.
//! - [`load`]: the learner's input gathered from the log, and the learning
//!   state rebuilt from it.
//!
//! Nothing here reads the clock: every call takes the [`learner::At`] to
//! rebuild at, which the caller reads once (`At::local(Local::now())`).

pub mod load;
pub mod overview;
pub mod preview;
pub mod session;
pub mod skips;

pub use load::{gather, gather_among, load};
pub use overview::{home, status, Home, Status};
pub use preview::{preview, Preview};
pub use session::{Action, AutoSession, SessionView, StepView};
