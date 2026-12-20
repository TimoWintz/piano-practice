//! Every number the planner is tuned by, in one place.
//!
//! Values are in "benefit" units: roughly, how much a step is worth doing
//! now, on the scale of a cold review's chance of being forgotten. The
//! planner ranks steps by benefit per minute.

// ---------------------------------------------------------------- time

/// Seconds per unfolded measure at full tempo, for an item without timed
/// takes yet.
pub const DEFAULT_SECS_PER_MEASURE: f64 = 4.0;

/// Seconds around each take: getting ready, and reading its report.
pub const TAKE_OVERHEAD_SECS: f64 = 15.0;

/// How much longer an untimed wait-mode pass lasts than a timed take of the
/// same step.
pub const WAIT_MODE_SLOWDOWN: f64 = 1.5;

/// Below this many seconds left, the session ends.
pub const MIN_STEP_SECS: f64 = 20.0;

/// With this many seconds left (or the preferred play-through's length, if
/// longer), the core gives way to the play-through closer.
pub const CLOSER_WINDOW_SECS: f64 = 150.0;

/// The most of the budget a play-through closer may take.
pub const CLOSER_MAX_SHARE: f64 = 0.3;

// ---------------------------------------------------------------- mini-blocks

/// Takes an acquisition or repair mini-block expects, for its estimate.
pub const EXPECTED_BLOCK_TAKES: u32 = 3;

/// A mini-block starts only with room for this many of its takes.
pub const MIN_BLOCK_TAKES_ROOM: u32 = 2;

/// The most takes in one acquisition or repair mini-block before rotating.
pub const MAX_BLOCK_TAKES: u32 = 4;

/// Consecutive `Again`s that end a mini-block.
pub const MAX_AGAINS_IN_ROW: u32 = 2;

/// Cold reviews in a row before an acquisition block (or new segment), if
/// one is waiting, gets a turn: the interleaving of the core.
pub const MAX_REVIEWS_IN_A_ROW: usize = 3;

// ---------------------------------------------------------------- new material

/// Brand-new segments entering acquisition per practice day in each Active
/// piece, in score order. Cold probes passed `Good`/`Easy` on the first go
/// enter retention directly and do not count against this cap.
pub const NEW_PER_PIECE_PER_DAY: usize = 2;

/// Brand-new segments entering acquisition per practice day, all pieces
/// together. Cold probes passed `Good`/`Easy` on the first go do not count.
pub const NEW_PER_DAY: usize = 2;

/// Segments on the acquisition ladder at once, all Active pieces together:
/// no new segment is started while this many are being learnt.
pub const MAX_ACQUIRING: usize = 4;

// ---------------------------------------------------------------- benefit

/// A Retention item is offered a cold review once its retrievability is
/// below this. FSRS schedules for 0.9; a little earlier is still useful
/// when the time is there, but a fresh item (stability about 2 days) is not
/// reviewed every day.
pub const REVIEW_BELOW_R: f64 = 0.92;

/// Weight of the chance of having forgotten an item (1 − R).
pub const FORGET_WEIGHT: f64 = 2.0;

/// Weight of the expected stability gain of a clean review,
/// `ln(S_good / S)`, scaled by the chance it is clean (R).
pub const GAIN_WEIGHT: f64 = 0.2;

/// The benefit of a first cold review: of a segment that graduated on a
/// warm take, or of a chain just unlocked.
pub const FIRST_REVIEW_BENEFIT: f64 = 0.6;

/// The benefit of an acquisition mini-block.
pub const ACQUISITION_BENEFIT: f64 = 0.6;

/// An acquisition item gains this share of its benefit for each practice
/// day since it was last played, so no piece starves.
pub const STALE_BOOST_PER_DAY: f64 = 0.15;

/// The most days [`STALE_BOOST_PER_DAY`] counts.
pub const STALE_BOOST_MAX_DAYS: i64 = 7;

/// An acquisition item with today's clean take at full tempo already
/// (graduation counts clean days, not takes) keeps this share of its
/// benefit for the rest of the day.
pub const CLEAN_TODAY: f64 = 0.2;

/// The benefit of starting a new segment (its cold probe): kept below a
/// fresh acquisition block's rate so a segment that just failed its probe
/// gets a ladder block before probing the next segment, while still
/// rotating in right after a block finishes.
pub const NEW_SEGMENT_BENEFIT: f64 = 0.12;

/// The benefit of a repair mini-block after a lapse today: high, so it
/// follows the lapse at once.
pub const REPAIR_BENEFIT: f64 = 3.0;

// ---------------------------------------------------------------- interleaving

/// Each mini-block an item already had this session scales its benefit by
/// this: rotate to other segments.
pub const ROTATION_DECAY: f64 = 0.5;

/// The item of the mini-block just finished is scaled by this, so it comes
/// back at once only when nothing else is left.
pub const SAME_ITEM_AGAIN: f64 = 0.1;

/// A step in the piece of the mini-block just finished is scaled by this:
/// interleave pieces.
pub const SAME_PIECE: f64 = 0.8;

// ---------------------------------------------------------------- indirect credit

/// Indirect credit (a clean play of a chain covering a segment, or the
/// reverse) counts for this many practice days.
pub const CREDIT_DAYS: i64 = 3;

/// How much fresh indirect credit of a whole item lowers its review's
/// benefit, fading out over [`CREDIT_DAYS`]. FSRS history is untouched.
pub const CREDIT_DISCOUNT: f64 = 0.6;
