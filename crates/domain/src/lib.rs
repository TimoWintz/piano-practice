//! The small value types the event log, the learner and the planner share:
//! what kind of item something is, how Auto schedule treats a piece, what
//! helped the player during a take, and the credit a take gives the items
//! it did not practise directly. Kept apart from `store` so that the
//! learning model and the planner need no database.

use chrono::{DateTime, Duration, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};

/// The hour of the night a practice day rolls over at, like Anki's.
pub const DAY_ROLLOVER_HOUR: i64 = 4;

/// The practice day `at` falls in, in `at`'s time zone: a practice day
/// rolls over at [`DAY_ROLLOVER_HOUR`], so a take at 1 a.m. counts towards
/// the evening before.
pub fn practice_day<Tz: TimeZone>(at: DateTime<Tz>) -> NaiveDate {
    (at - Duration::hours(DAY_ROLLOVER_HOUR)).date_naive()
}

/// The kinds of item in docs/DESIGN.md. Only segments exist so far; the
/// others are named so that the log can hold them when they come.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ItemType {
    /// A phrase of a piece, or one of its hand and tempo variants.
    #[default]
    Segment,
    /// The join between two segments.
    Seam,
    /// A section or the whole piece, made of segments.
    Chain,
    Technique,
    SkillNode,
    ReadingDrill,
}

impl ItemType {
    pub const ALL: [ItemType; 6] = [
        ItemType::Segment,
        ItemType::Seam,
        ItemType::Chain,
        ItemType::Technique,
        ItemType::SkillNode,
        ItemType::ReadingDrill,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ItemType::Segment => "segment",
            ItemType::Seam => "seam",
            ItemType::Chain => "chain",
            ItemType::Technique => "technique",
            ItemType::SkillNode => "skill_node",
            ItemType::ReadingDrill => "reading_drill",
        }
    }
}

impl std::fmt::Display for ItemType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for ItemType {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        ItemType::ALL
            .into_iter()
            .find(|t| t.as_str() == s)
            .ok_or_else(|| format!("unknown item type {s:?}"))
    }
}

/// How Auto schedule treats a piece in the library. Free play offers every
/// piece whatever its status.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum PieceStatus {
    /// New segments are started, and learnt ones reviewed.
    Active,
    /// Learnt segments are reviewed; no new ones are started.
    Maintaining,
    /// Not scheduled: played in Free play only. A piece is paused until the
    /// player says otherwise, so trying pieces never floods the schedule.
    #[default]
    Paused,
}

impl PieceStatus {
    pub const ALL: [PieceStatus; 3] = [
        PieceStatus::Active,
        PieceStatus::Maintaining,
        PieceStatus::Paused,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            PieceStatus::Active => "active",
            PieceStatus::Maintaining => "maintaining",
            PieceStatus::Paused => "paused",
        }
    }
}

impl std::fmt::Display for PieceStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for PieceStatus {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        PieceStatus::ALL
            .into_iter()
            .find(|t| t.as_str() == s)
            .ok_or_else(|| format!("unknown practice status {s:?}: active, maintaining or paused"))
    }
}

/// What helped the player during a take. Any guidance keeps a take from
/// being a cold review.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Guidance {
    /// Unguided.
    #[default]
    None,
    /// A metronome clicked through the take.
    Metronome,
    /// Wait mode: the score waited for each onset's notes, untimed. Its
    /// takes are ungraded, but still play their bars.
    Wait,
}

impl Guidance {
    pub const ALL: [Guidance; 3] = [Guidance::None, Guidance::Metronome, Guidance::Wait];

    pub fn as_str(self) -> &'static str {
        match self {
            Guidance::None => "none",
            Guidance::Metronome => "metronome",
            Guidance::Wait => "wait",
        }
    }
}

impl std::fmt::Display for Guidance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for Guidance {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        Guidance::ALL
            .into_iter()
            .find(|t| t.as_str() == s)
            .ok_or_else(|| format!("unknown guidance {s:?}: none, metronome or wait"))
    }
}

/// What a take was recorded as: meant as a cold review, or practice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum TakeMode {
    /// Meant as the day's cold review: unguided, keep-going. Whether it
    /// counts as one is decided from the log.
    Cold,
    #[default]
    Practice,
}

impl TakeMode {
    pub const ALL: [TakeMode; 2] = [TakeMode::Cold, TakeMode::Practice];

    pub fn as_str(self) -> &'static str {
        match self {
            TakeMode::Cold => "cold",
            TakeMode::Practice => "practice",
        }
    }
}

impl std::fmt::Display for TakeMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for TakeMode {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        TakeMode::ALL
            .into_iter()
            .find(|t| t.as_str() == s)
            .ok_or_else(|| format!("unknown take mode {s:?}: cold or practice"))
    }
}

/// Part of another item's material that a take played: implicit practice,
/// kept apart from the take's direct review of its own item.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IndirectCredit {
    pub item_id: i64,
    /// The share of the item's material the take played, from 0 to 1.
    pub share: f64,
}
