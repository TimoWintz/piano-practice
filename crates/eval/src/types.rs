//! What an evaluation is made of: the thresholds it was graded with, the
//! alignment, the findings, the metrics, the passages played and the
//! outcome.

use score::{Hand, OccurrenceId, Position};
use serde::{Deserialize, Serialize};
use std::fmt;
use ts_rs::TS;

/// Detection and grading thresholds. Stored with every evaluation so grades
/// can be recalibrated and recomputed from the raw metrics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct Thresholds {
    /// Notes of one written chord may arrive this far apart (ms).
    pub chord_spread_ms: f64,
    /// A hesitation needs the gap to be this many times the written interval...
    pub hesitation_min_ratio: f64,
    /// ...and longer than written by at least this many quarters...
    pub hesitation_min_quarters: f64,
    /// ...and by at least this many milliseconds.
    pub hesitation_min_ms: f64,
    /// A gap longer than written by this many quarters (and ms) is a stop.
    pub stop_min_quarters: f64,
    pub stop_min_ms: f64,
    /// This many unplayed groups at the end of a take mean the player stopped.
    pub stop_trailing_groups: usize,
    /// Extra notes repeating at least this many written notes mean a restart.
    pub restart_min_notes: usize,
    /// Neighbouring intervals on each side used to estimate local tempo.
    pub tempo_window: usize,
    /// Passing standard: pitch errors allowed (the larger of the two limits).
    pub pass_max_pitch_errors: u32,
    pub pass_max_pitch_error_rate: f64,
    pub pass_max_hesitations: u32,
    /// Passing standard: minimum tempo as a fraction of the target.
    pub pass_min_tempo_ratio: f64,
    /// Good: clean at this fraction of the target tempo or faster.
    pub good_min_tempo_ratio: f64,
    /// Easy: clean, at least this fraction of the target, with even timing.
    pub easy_min_tempo_ratio: f64,
    pub easy_max_timing_rms_quarters: f64,
    /// A staccato note held longer than this fraction of its value is reported.
    pub staccato_max_ratio: f64,
}

impl Default for Thresholds {
    fn default() -> Self {
        Thresholds {
            chord_spread_ms: 120.0,
            hesitation_min_ratio: 1.35,
            hesitation_min_quarters: 0.4,
            hesitation_min_ms: 180.0,
            stop_min_quarters: 4.0,
            stop_min_ms: 2500.0,
            stop_trailing_groups: 2,
            restart_min_notes: 4,
            tempo_window: 3,
            pass_max_pitch_errors: 2,
            pass_max_pitch_error_rate: 0.05,
            pass_max_hesitations: 1,
            pass_min_tempo_ratio: 0.6,
            good_min_tempo_ratio: 0.97,
            easy_min_tempo_ratio: 1.05,
            easy_max_timing_rms_quarters: 0.06,
            staccato_max_ratio: 0.7,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Rating {
    Again,
    Hard,
    Good,
    Easy,
}

impl Rating {
    /// The rating as the log stores it: `again`, `hard`, `good` or `easy`.
    pub fn as_str(self) -> &'static str {
        match self {
            Rating::Again => "again",
            Rating::Hard => "hard",
            Rating::Good => "good",
            Rating::Easy => "easy",
        }
    }
}

impl fmt::Display for Rating {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Rating::Again => "Again",
            Rating::Hard => "Hard",
            Rating::Good => "Good",
            Rating::Easy => "Easy",
        })
    }
}

impl std::str::FromStr for Rating {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        match s.to_ascii_lowercase().as_str() {
            "again" => Ok(Rating::Again),
            "hard" => Ok(Rating::Hard),
            "good" => Ok(Rating::Good),
            "easy" => Ok(Rating::Easy),
            _ => Err(format!("unknown rating {s:?}")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum Outcome {
    Graded {
        rating: Rating,
        reasons: Vec<String>,
    },
    Ungraded {
        reason: String,
    },
}

impl Outcome {
    /// The grade as the log stores it, or `ungraded`.
    pub fn name(&self) -> &'static str {
        self.rating().map_or("ungraded", Rating::as_str)
    }

    pub fn rating(&self) -> Option<Rating> {
        match self {
            Outcome::Graded { rating, .. } => Some(*rating),
            Outcome::Ungraded { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum NoteStatus {
    Correct,
    Wrong,
    Missed,
    /// After the take stopped or the capture failed.
    Unplayed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct AlignedNote {
    pub occurrence: OccurrenceId,
    pub group: usize,
    pub hand: Hand,
    pub written: u8,
    pub status: NoteStatus,
    /// Index into the take's played notes.
    pub played: Option<usize>,
    pub played_pitch: Option<u8>,
    pub t_ms: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct AlignedExtra {
    pub played: usize,
    pub pitch: u8,
    pub t_ms: f64,
    pub near_group: usize,
    /// Part of a detected restart rather than a stray note.
    pub in_restart: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct GroupTiming {
    pub group: usize,
    pub position: Position,
    pub onset_q: f64,
    /// Mean onset of the played notes aligned to this group.
    pub t_ms: Option<f64>,
    /// Deviation from the local tempo fitted on neighbouring onsets.
    pub residual_ms: Option<f64>,
    /// The same deviation in quarters of the local tempo: what the evenness
    /// of the timing (`timing_rms_quarters`) is measured from.
    #[serde(default)]
    pub residual_quarters: Option<f64>,
    /// The local tempo fitted on neighbouring onsets, in quarters a minute.
    #[serde(default)]
    pub local_bpm: Option<f64>,
    /// The first onset after a stop, hesitation or restart: the local tempo
    /// is fitted afresh from here, so it does not run across the gap.
    #[serde(default)]
    pub run_start: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct Alignment {
    pub notes: Vec<AlignedNote>,
    pub extras: Vec<AlignedExtra>,
    pub groups: Vec<GroupTiming>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Finding {
    WrongNote {
        position: Position,
        hand: Hand,
        occurrence: OccurrenceId,
        written: u8,
        played: u8,
        t_ms: f64,
    },
    MissedNote {
        position: Position,
        hand: Hand,
        occurrence: OccurrenceId,
        written: u8,
    },
    ExtraNote {
        position: Position,
        played: u8,
        t_ms: f64,
    },
    Hesitation {
        position: Position,
        gap_ms: f64,
        expected_ms: f64,
        excess_ms: f64,
        excess_quarters: f64,
    },
    /// The player stopped: mid-passage (`gap_ms` set) or before the end.
    Stop {
        position: Position,
        gap_ms: Option<f64>,
    },
    Restart {
        position: Position,
        t_ms: f64,
        notes: usize,
    },
}

impl Finding {
    pub fn position(&self) -> &Position {
        match self {
            Finding::WrongNote { position, .. }
            | Finding::MissedNote { position, .. }
            | Finding::ExtraNote { position, .. }
            | Finding::Hesitation { position, .. }
            | Finding::Stop { position, .. }
            | Finding::Restart { position, .. } => position,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Finding::WrongNote { .. } => "wrong_note",
            Finding::MissedNote { .. } => "missed_note",
            Finding::ExtraNote { .. } => "extra_note",
            Finding::Hesitation { .. } => "hesitation",
            Finding::Stop { .. } => "stop",
            Finding::Restart { .. } => "restart",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct HandStats {
    pub duration_ratio_median: Option<f64>,
    pub velocity_mean: Option<f64>,
    pub velocity_sd: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct Metrics {
    pub notes_expected: u32,
    pub notes_correct: u32,
    pub wrong: u32,
    pub missed: u32,
    pub extra: u32,
    pub unplayed: u32,
    pub hesitations: u32,
    pub stops: u32,
    pub restarts: u32,
    pub reached_end: bool,
    pub played_notes: u32,
    pub take_ms: f64,
    pub target_bpm: f64,
    /// Tempo while playing, with hesitations and stops taken out.
    pub playing_bpm: Option<f64>,
    /// First to last onset, pauses included.
    pub effective_bpm: Option<f64>,
    pub tempo_ratio: Option<f64>,
    pub timing_rms_quarters: Option<f64>,
    pub timing_max_quarters: Option<f64>,
    pub timing_max_at: Option<Position>,
    /// Right-hand minus left-hand onset where both hands strike together.
    pub hand_sync_mean_abs_ms: Option<f64>,
    pub hand_sync_max_abs_ms: Option<f64>,
    pub hand_sync_max_at: Option<Position>,
    pub chord_spread_max_ms: Option<f64>,
    pub right: HandStats,
    pub left: HandStats,
    /// Right-hand mean velocity minus left-hand.
    pub voicing_velocity_diff: Option<f64>,
    pub staccato_held: Vec<Position>,
    pub pedal_presses: u32,
    pub pedal_down_fraction: f64,
}

/// A stretch of the score the player actually reached, for exposure logging.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct Passage {
    pub from: Position,
    pub to: Position,
    pub unfolded_from: usize,
    pub unfolded_to: usize,
    pub written_measures: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct Evaluation {
    pub evaluator_version: String,
    pub thresholds: Thresholds,
    pub alignment: Alignment,
    pub findings: Vec<Finding>,
    pub metrics: Metrics,
    pub passages: Vec<Passage>,
    pub outcome: Outcome,
}
