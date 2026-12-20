//! Append-only SQLite event log.
//!
//! Rows are only ever inserted: triggers reject UPDATE and DELETE. A scoring
//! change appends a new evaluation that points at the take (and at the
//! evaluation it replaces). The schema is plain so it can be read from R with
//! DBI/RSQLite.
//!
//! What a take was played against is kept apart from what the player may
//! change later. An item (`items`, with its bars in `segments`) is an
//! immutable anchor: takes point at it, and its revision hashes only what
//! defines it. Its name, target tempo and whether it is archived are
//! settings (`item_settings`), appended like everything else: the latest
//! row of each field wins, and before any, the values the item was defined
//! with. A hand or tempo variant takes its name and tempo from its segment.
//! A piece's practice status (`piece_settings`) is kept the same way.

pub use domain::{Guidance, ItemType, PieceStatus, TakeMode};
pub use score::Hands;

use rusqlite::Connection;

mod items;
mod meta;
mod reviews;
mod schema;
mod scores;
mod takes;

pub use items::*;
pub use reviews::*;
pub use scores::*;
pub use takes::*;

pub const SCHEMA_VERSION: i64 = 7;

/// A player's log: one SQLite file (or an in-memory database, for tests).
pub struct Store {
    conn: Connection,
}
