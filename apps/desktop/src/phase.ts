// Where the practice panel is in a take, and how capture events move it
// on: ready → starting → recording → saving → report. Pure, and tested
// (test/phase.test.ts); setPhase (state.ts) applies a phase to the window.

import type { CaptureEvent, PieceView, Rating, ReportSaved, Saved, Slip, SlipKind, TakeResult } from "./types";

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
      /** In wait mode, the onset the score waits for: the `index`-th (0-based) of `of`. */
      wait: { index: number; of: number } | null;
    }
  | { kind: "saving"; notices: string[] }
  | { kind: "report"; result: TakeResult; saved: Saved | null; review: ReviewState | null; draft: ReportDraft };

/** The Report dialog of a take's report: the player's comment, and where
 * the report was last saved. */
export interface ReportDraft {
  open: boolean;
  comment: string;
  saving: boolean;
  saved: ReportSaved | null;
}

/** The player's corrections of a graded take's report, saved as they are made. */
export interface ReviewState {
  /** The grade the player gives, if not the evaluator's. */
  rating: Rating | null;
  disputed: number[];
  missed: Slip[];
  /** Whether taps on the score add missed slips. */
  picking: boolean;
  slipKind: SlipKind;
  pass: number;
  message: string | null;
  /** A save is on its way, and whether another must follow it. */
  saving: boolean;
  again: boolean;
}

/** Auto schedule's home, Free play's pieces, or a piece's practice (in
 * Free play, or as a session's step). */
export type Screen = "auto" | "library" | "practice";

export type Recording = Extract<Phase, { kind: "recording" }>;

/** A take is under way: the window shows the score and the take, nothing
 * else, and nothing else can be opened until it is over. */
export function isFocus(p: Phase): boolean {
  return p.kind === "starting" || p.kind === "recording" || p.kind === "saving";
}

/** Whether Record can start a take from here. */
export function canRecord(p: Phase): boolean {
  return p.kind === "ready" || p.kind === "report";
}

/** The phase a capture event moves the take to: the same object when it
 * changes nothing. The first event of a take starts the recording; `end`
 * hands it over to grading, which still hears of what went wrong. */
export function capture(p: Phase, e: CaptureEvent, now: number): Phase {
  if (p.kind === "starting") p = { kind: "recording", count: null, playing: false, bar: null, notes: 0, since: now, notices: [], wait: null };
  const notice = noticeOf(e);
  if (p.kind === "saving") return notice ? { ...p, notices: [...p.notices, notice] } : p;
  if (p.kind !== "recording") return p;
  switch (e.event) {
    case "count":
      return { ...p, count: { n: e.n, i: e.i, of: e.of } };
    case "play":
    case "ready":
      return p.playing ? p : { ...p, playing: true };
    case "bar":
      return { ...p, playing: true, bar: e.index };
    case "note":
      return p.notes === e.count ? p : { ...p, notes: e.count };
    case "wait_for":
      return p.playing && p.wait?.index === e.index && p.wait.of === e.of ? p : { ...p, playing: true, wait: { index: e.index, of: e.of } };
    case "completed":
      return p.wait && p.wait.index !== p.wait.of ? { ...p, wait: { index: p.wait.of, of: p.wait.of } } : p;
    case "end":
      return { kind: "saving", notices: p.notices };
  }
  return notice ? { ...p, notices: [...p.notices, notice] } : p;
}

/** What the panel says of an event that changes how the take is heard or
 * kept. */
function noticeOf(e: CaptureEvent): string | null {
  switch (e.event) {
    case "no_click_output":
      return `No clicks: ${e.reason}. Count on screen.`;
    case "echoes_removed":
      return `${e.count} clicks echoed back by the piano were left out.`;
    case "capture_failed":
      return `Capture failed: ${e.reason}`;
  }
  return null;
}

/** The take is saved: grading, if the take was still running. */
export function saved(p: Phase): Phase {
  if (p.kind === "starting") return { kind: "saving", notices: [] };
  if (p.kind === "recording") return { kind: "saving", notices: p.notices };
  return p;
}
