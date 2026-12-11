// The shapes the Rust side sends and takes. They are generated from the
// Rust types into ./bindings (see crates/schedule/tests/bindings.rs); only
// the window's own narrowings and combinations are written here.

import type { Annotated } from "./bindings/Annotated";
import type { SegmentView } from "./bindings/SegmentView";

export type { Action } from "./bindings/Action";
export type { AlignedNote } from "./bindings/AlignedNote";
export type { Arrangement } from "./bindings/Arrangement";
export type { BarInfo } from "./bindings/BarInfo";
export type { CaptureEvent } from "./bindings/CaptureEvent";
export type { ClickSound } from "./bindings/ClickSound";
export type { Cue } from "./bindings/Cue";
export type { CueBar } from "./bindings/CueBar";
export type { Evaluation } from "./bindings/Evaluation";
export type { Finding } from "./bindings/Finding";
export type { FindingLine } from "./bindings/FindingLine";
export type { GroupTiming } from "./bindings/GroupTiming";
export type { Hand } from "./bindings/Hand";
export type { Hands } from "./bindings/Hands";
export type { Health } from "./bindings/Health";
export type { Home } from "./bindings/Home";
export type { LadderStep } from "./bindings/LadderStep";
export type { ItemChange } from "./bindings/ItemChange";
export type { Label } from "./bindings/Label";
export type { Library } from "./bindings/Library";
export type { LibraryPiece } from "./bindings/LibraryPiece";
export type { Marker } from "./bindings/Marker";
export type { MarkStatus } from "./bindings/MarkStatus";
export type { Metrics } from "./bindings/Metrics";
export type { NoteEntry } from "./bindings/NoteEntry";
export type { NoteMark } from "./bindings/NoteMark";
export type { OffsetPoint } from "./bindings/OffsetPoint";
export type { Outcome } from "./bindings/Outcome";
export type { PieceLine } from "./bindings/PieceLine";
export type { PieceStatusChange } from "./bindings/PieceStatusChange";
export type { PieceView } from "./bindings/PieceView";
export type { Ports } from "./bindings/Ports";
export type { Position } from "./bindings/Position";
export type { PreviewSegment } from "./bindings/PreviewSegment";
export type { Profile } from "./bindings/Profile";
export type { Profiles } from "./bindings/Profiles";
export type { Query } from "./bindings/Query";
export type { Rating } from "./bindings/Rating";
export type { ReportSaved } from "./bindings/ReportSaved";
export type { ReportView } from "./bindings/ReportView";
export type { Review } from "./bindings/Review";
export type { Saved } from "./bindings/Saved";
export type { SegmentBar } from "./bindings/SegmentBar";
export type { SegmentGroup } from "./bindings/SegmentGroup";
export type { SegmentSummary } from "./bindings/SegmentSummary";
export type { SegmentView } from "./bindings/SegmentView";
export type { SessionEnd } from "./bindings/SessionEnd";
export type { SessionView } from "./bindings/SessionView";
export type { Sort } from "./bindings/Sort";
export type { TagCount } from "./bindings/TagCount";
export type { TakeRequest } from "./bindings/TakeRequest";
export type { TakeResult } from "./bindings/TakeResult";
export type { StepKind } from "./bindings/StepKind";
export type { StepView } from "./bindings/StepView";
export type { TakeSummary } from "./bindings/TakeSummary";
export type { TempoView } from "./bindings/TempoView";
export type { Thresholds } from "./bindings/Thresholds";

/** What the score pane engraves: a segment, or a piece being previewed
 * (whose `bars` are the segment picked in the preview, or none). */
export type Engraving = Pick<SegmentView, "xml" | "bars" | "notes" | "score_bars" | "hands">;

/** The kinds of slip a player can name (practice::labels::KINDS). */
export type SlipKind = "wrong_note" | "missed_note" | "extra_note" | "pitch" | "hesitation" | "stop" | "restart";

/** A slip on the score (practice::labels::Annotated), as the window places one. */
export type Slip = Omit<Annotated, "kind"> & { kind: SlipKind };

/** A piece's practice status: whether Auto schedule practises it. */
export type PieceStatus = "active" | "maintaining" | "paused";
