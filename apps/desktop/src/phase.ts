// Where the practice panel is in a take, and how capture events move it
// on: ready → starting → recording → saving → report. Pure, and tested
// (test/phase.test.ts); setPhase (state.ts) applies a phase to the window.

import type { PieceView, Rating, Saved, Slip, SlipKind, TakeResult } from "./types";

export type Phase =
  | { kind: "empty" }
  /** A repertoire piece not yet added, and the segment shaded on it. */
  | { kind: "preview"; piece: PieceView; segment: number | null }
  | { kind: "ready" }
  | { kind: "starting" }
  | {
      kind: "recording";
      count: { n: number; i: number; of: number } | null;
      playing: boolean;
      /** The bar the player is at (by the target tempo with the metronome): an index into cue.bars. */
      bar: number | null;
      notes: number;
      since: number;
      notices: string[];
    }
  | { kind: "saving"; notices: string[] }
  | { kind: "report"; result: TakeResult; saved: Saved | null; review: ReviewState | null };

/** The player's corrections of a graded take's report, saved as they are made. */
export interface ReviewState {
  /** The grade the player gives, if not the evaluator's. */
  rating: Rating | null;
  disputed: number[];
  missed: Slip[];
  gradeOpen: boolean;
  /** Whether taps on the score add missed slips. */
  picking: boolean;
  slipKind: SlipKind;
  pass: number;
  message: string | null;
  /** A save is on its way, and whether another must follow it. */
  saving: boolean;
  again: boolean;
}

export type Screen = "library" | "practice";

/** A take is under way: the window shows the score and the take, nothing else. */
export function isFocus(p: Phase): boolean {
  return p.kind === "starting" || p.kind === "recording" || p.kind === "saving";
}
