// The shapes the Rust side sends and takes. They are generated from the
// Rust types into ./bindings (see apps/desktop/bindings); only the window's
// own narrowings and combinations are written here.

import type { SegmentView } from "./bindings/SegmentView";

export type { Action } from "./bindings/Action";
export type { Arrangement } from "./bindings/Arrangement";
export type { CaptureEvent } from "./bindings/CaptureEvent";
export type { ClickSound } from "./bindings/ClickSound";
export type { Hands } from "./bindings/Hands";
export type { Health } from "./bindings/Health";
export type { Home } from "./bindings/Home";
export type { ItemChange } from "./bindings/ItemChange";
export type { Library } from "./bindings/Library";
export type { LibraryPiece } from "./bindings/LibraryPiece";
export type { Marker } from "./bindings/Marker";
export type { NoteEntry } from "./bindings/NoteEntry";
export type { NoteMark } from "./bindings/NoteMark";
export type { OffsetPoint } from "./bindings/OffsetPoint";
export type { PieceStatus } from "./bindings/PieceStatus";
export type { PieceStatusChange } from "./bindings/PieceStatusChange";
export type { PieceView } from "./bindings/PieceView";
export type { Ports } from "./bindings/Ports";
export type { Profiles } from "./bindings/Profiles";
export type { Query } from "./bindings/Query";
export type { Rating } from "./bindings/Rating";
export type { ReportSaved } from "./bindings/ReportSaved";
export type { ReportView } from "./bindings/ReportView";
export type { Review } from "./bindings/Review";
export type { Saved } from "./bindings/Saved";
export type { SegmentGroup } from "./bindings/SegmentGroup";
export type { SegmentSummary } from "./bindings/SegmentSummary";
export type { SegmentView } from "./bindings/SegmentView";
export type { SessionView } from "./bindings/SessionView";
export type { Sort } from "./bindings/Sort";
export type { TakeRequest } from "./bindings/TakeRequest";
export type { TakeResult } from "./bindings/TakeResult";
export type { StepKind } from "./bindings/StepKind";
export type { StepView } from "./bindings/StepView";
export type { TakeSummary } from "./bindings/TakeSummary";
export type { TempoView } from "./bindings/TempoView";

/** What the score pane engraves: a segment, or a piece being previewed
 * (whose `bars` are the segment picked in the preview, or none). */
export type Engraving = Pick<SegmentView, "xml" | "bars" | "notes" | "score_bars" | "hands">;
