// The shapes the Rust side sends, as serde writes them.

export type Hand = "right" | "left";
/** The hands a segment asks for. */
export type Hands = "both" | "right" | "left";
export type Rating = "again" | "hard" | "good" | "easy";

export interface NoteEntry {
  id: number;
  /** Written measure index: engraved measures in document order. */
  measure: number;
  bar: string;
  staff: number;
  onset_q: number;
  beat: number;
  pitch: number;
  hand: Hand;
  /** Continues a tie on every visit: drawn, never struck. */
  tied: boolean;
  /** In a part the player does not play, such as a duet's secondo
   * (absent in older fixtures). */
  accompaniment?: boolean;
}

export interface BarInfo {
  label: string;
  beats: number;
  beat_type: number;
  length_q: number;
}

export interface SegmentBar {
  bar: string;
  /** Written measure index. */
  measure: number;
  passes: number[];
}

export interface FirstNotes {
  position: string;
  after_rest: boolean;
  hands: string[];
}

export interface Cue {
  heading: string;
  beats: number;
  beat_type: number;
  target_bpm: number;
  first: FirstNotes | null;
  beat: number;
  beats_per_bar: number;
  count_in_clicks: number;
  /** Seconds from the first count-in click to the segment's start (absent
   * in older fixtures). */
  lead_in?: number;
  /** Lowest and highest pitch of the segment (absent in older fixtures). */
  range?: [number, number] | null;
  /** The segment's bars in playing order, repeats unfolded. */
  bars: CueBar[];
  /** Seconds from the segment's first beat to the end of its last bar. */
  length: number;
  /** Seconds from the segment's first beat to its first note. */
  first_onset: number;
}

export interface CueBar {
  /** Written measure index. */
  measure: number;
  bar: string;
  pass: number;
  /** The bar's own time signature (absent in older fixtures). */
  beats?: number;
  beat_type?: number;
  /** Seconds after the segment's first beat, at the target tempo. */
  start: number;
}

export interface SegmentView {
  segment_id: number;
  name: string;
  title: string;
  description: string;
  spec: string;
  target_bpm: number;
  /** One hand alone, or both (absent in older fixtures: both). */
  hands?: Hands;
  /** Tempo as a share of the base segment's, in percent (absent: 100). */
  tempo_percent?: number;
  /** First and last unfolded measure, shared by a segment's variants. */
  unfolded_start?: number;
  unfolded_end?: number;
  xml: string;
  bars: SegmentBar[];
  cue: Cue;
  notes: NoteEntry[];
  score_bars: BarInfo[];
  /** Written measure index of each unfolded measure. */
  unfolded: number[];
  pdf_url: string | null;
  credit: string | null;
}

/** What the score pane engraves: a segment, or a piece being previewed
 * (whose `bars` are the segment picked in the preview, or none). */
export type Engraving = Pick<SegmentView, "xml" | "bars" | "notes" | "score_bars" | "hands">;

/** A segment a repertoire piece would bring. */
export interface PreviewSegment {
  spec: string;
  name: string;
  description: string;
  notes: number;
  bars: SegmentBar[];
}

/** A repertoire piece before it is added (`practice::view::PieceView`). */
export interface PieceView {
  piece_id: string;
  title: string;
  composer: string;
  collection: string | null;
  level: number;
  tags: string[];
  tempo: number;
  time: string;
  xml: string;
  notes: NoteEntry[];
  score_bars: BarInfo[];
  segments: PreviewSegment[];
  pdf_url: string | null;
  credit: string;
}

export interface SegmentSummary {
  id: number;
  /** "segment", or another kind of item. */
  item_type?: string;
  /** For a hand or tempo variant: the segment it was made from. */
  parent_id?: number | null;
  name: string;
  spec: string;
  target_bpm: number;
  hands?: Hands;
  tempo_percent?: number;
  unfolded_start?: number;
  unfolded_end?: number;
  takes: number;
  /** Id of the latest take; the highest across variants was played last. */
  last_take?: number | null;
  last: string | null;
}

export interface LibraryPiece {
  id: string | null;
  title: string;
  composer: string | null;
  level: number | null;
  licence: string | null;
  /** The set it comes from: "Album for the Young op. 68". */
  collection: string | null;
  /** Curated and read from the score (practice::catalogue). */
  tags: string[];
  bars: number | null;
  /** "2/4", or "3/4, 4/4" when it changes. */
  time: string | null;
  /** Target tempo, quarter notes per minute. */
  tempo: number | null;
  added: boolean;
  segments: SegmentSummary[];
}

export interface Library {
  db_path: string;
  /** The name of the profile whose pieces these are. */
  profile: string;
  pieces: LibraryPiece[];
}

/** A player on this computer, with the pieces they added and their takes. */
export interface Profile {
  /** "default" for the first profile. */
  id: string;
  name: string;
}

export interface Profiles {
  /** The open profile's id; null when PIANO_DB names the one event log. */
  current: string | null;
  profiles: Profile[];
}

export interface Ports {
  inputs: string[];
  outputs: string[];
}

export type ClickSound = "piano" | "drums" | "off";

export interface TakeRequest {
  segment: number;
  /** Play on the computer keyboard instead of the MIDI piano. */
  keyboard: boolean;
  cold: boolean;
  tempo: number | null;
  count_in: number;
  port: string | null;
  click_port: string | null;
  click: ClickSound;
  metronome: boolean;
  silence: number;
}

export type CaptureEvent =
  | { event: "opened"; input: string }
  | { event: "click_output"; output: string }
  | { event: "no_click_output"; reason: string }
  | { event: "ready" }
  | { event: "count"; n: number; i: number; of: number }
  /** `beat`: the beat the segment starts on, with a metronome click; null
   * between beats or without the metronome (absent in older builds). */
  | { event: "play"; beat?: number | null }
  | { event: "tick"; n: number }
  | { event: "bar"; index: number; measure: number; pass: number }
  | { event: "end" }
  | { event: "note"; count: number }
  | { event: "echoes_removed"; count: number }
  | { event: "capture_failed"; reason: string };

export interface Saved {
  take_id: number;
  graded: boolean;
  cold_review: boolean;
  cold_note: string | null;
}

export interface Position {
  bar: string;
  beat: number;
  pass: number;
  repeated: boolean;
  unfolded_measure: number;
}

export interface OccurrenceId {
  note: number;
  pass: number;
}

export type Finding =
  | { kind: "wrong_note"; position: Position; hand: Hand; occurrence: OccurrenceId; written: number; played: number; t_ms: number }
  | { kind: "missed_note"; position: Position; hand: Hand; occurrence: OccurrenceId; written: number }
  | { kind: "extra_note"; position: Position; played: number; t_ms: number }
  | { kind: "hesitation"; position: Position; gap_ms: number; expected_ms: number; excess_ms: number; excess_quarters: number }
  | { kind: "stop"; position: Position; gap_ms: number | null }
  | { kind: "restart"; position: Position; t_ms: number; notes: number };

export type NoteStatus = "correct" | "wrong" | "missed" | "unplayed";

export interface AlignedNote {
  occurrence: OccurrenceId;
  group: number;
  hand: Hand;
  written: number;
  status: NoteStatus;
  played: number | null;
  played_pitch: number | null;
  t_ms: number | null;
}

export interface HandStats {
  duration_ratio_median: number | null;
  velocity_mean: number | null;
  velocity_sd: number | null;
}

export interface Metrics {
  notes_expected: number;
  notes_correct: number;
  wrong: number;
  missed: number;
  extra: number;
  unplayed: number;
  hesitations: number;
  stops: number;
  restarts: number;
  reached_end: boolean;
  played_notes: number;
  take_ms: number;
  target_bpm: number;
  playing_bpm: number | null;
  effective_bpm: number | null;
  tempo_ratio: number | null;
  timing_rms_quarters: number | null;
  timing_max_quarters: number | null;
  timing_max_at: Position | null;
  hand_sync_mean_abs_ms: number | null;
  chord_spread_max_ms: number | null;
  right: HandStats;
  left: HandStats;
}

export type Outcome =
  | { status: "graded"; rating: Rating; reasons: string[] }
  | { status: "ungraded"; reason: string };

/** When a written chord or note was played, and how far off the pulse. */
export interface GroupTiming {
  group: number;
  position: Position;
  onset_q: number;
  t_ms: number | null;
  residual_ms: number | null;
  /** Offset from the local pulse in quarter notes; absent in older evaluations. */
  residual_quarters?: number | null;
  /** Local tempo fitted on the neighbouring onsets; absent in older evaluations. */
  local_bpm?: number | null;
  /** The first onset after a stop, hesitation or restart. */
  run_start?: boolean;
}

/** The grading thresholds the report explains a grade with. */
export interface Thresholds {
  pass_min_tempo_ratio: number;
  good_min_tempo_ratio: number;
  easy_min_tempo_ratio: number;
  easy_max_timing_rms_quarters: number;
}

export interface Evaluation {
  evaluator_version: string;
  thresholds: Thresholds;
  alignment: { notes: AlignedNote[]; groups: GroupTiming[] };
  findings: Finding[];
  metrics: Metrics;
  passages: { from: Position; to: Position }[];
  outcome: Outcome;
}

export type SlipKind =
  | "wrong_note"
  | "missed_note"
  | "extra_note"
  | "pitch"
  | "hesitation"
  | "stop"
  | "restart";

/** A slip on the score (practice::labels::Annotated). */
export interface Slip {
  kind: SlipKind;
  bar: string;
  beat?: number;
  pass?: number;
}

/** A label from before reviews: a grade and slips, given blind. */
export interface Label {
  rating: Rating;
  events: Slip[];
  held_out: boolean;
}

/** The player's review of a take's report. Leaving the report alone is a
 * review with nothing corrected. */
export interface Review {
  /** The player's grade: the evaluator's unless corrected. */
  rating: Rating;
  corrected: boolean;
  /** Findings marked as not a mistake, as indices into the evaluation's. */
  disputed: number[];
  /** Slips the evaluator did not find. */
  missed: Slip[];
  held_out: boolean;
}

export interface TakeSummary {
  id: number;
  segment_id: number;
  recorded_at: string;
  practice_day: string;
  mode: string;
  guidance: string;
  target_bpm: number;
  grade: string | null;
  cold_review: boolean;
  labelled: boolean;
}

export interface TakeResult {
  take: TakeSummary;
  headline: string;
  evaluation: Evaluation;
  report: string;
  label: Label | null;
  review: Review | null;
}
