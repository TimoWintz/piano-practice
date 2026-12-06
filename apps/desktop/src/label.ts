// Slips placed on the score by the player (the ones the evaluator missed),
// and the grades they can give a take instead of the evaluator's.

import type { Rating, SegmentView, Slip, SlipKind } from "./types";

export const SLIP_KINDS: { kind: SlipKind; label: string; hint: string }[] = [
  { kind: "pitch", label: "Note slip", hint: "a wrong, missed or extra note, if you are not sure which" },
  { kind: "wrong_note", label: "Wrong note", hint: "" },
  { kind: "missed_note", label: "Missed note", hint: "" },
  { kind: "extra_note", label: "Extra note", hint: "" },
  { kind: "hesitation", label: "Hesitation", hint: "" },
  { kind: "stop", label: "Stop", hint: "" },
  { kind: "restart", label: "Restart", hint: "" },
];

export const RATINGS: { rating: Rating; label: string; hint: string }[] = [
  { rating: "again", label: "Again", hint: "stopped, restarted, or below the passing standard" },
  { rating: "hard", label: "Hard", hint: "passed, with slips, hesitation or a slow tempo" },
  { rating: "good", label: "Good", hint: "clean at the target tempo" },
  { rating: "easy", label: "Easy", hint: "clean, above the target tempo, even" },
];

/** A place on the score the player clicked. */
export interface ScoreSpot {
  bar: string;
  /** Set when a note was clicked. */
  beat?: number;
}

/** Passes over `bar` within the segment (more than one inside repeats). */
export function passesOf(view: SegmentView, bar: string): number[] {
  return view.bars.find((b) => b.bar === bar)?.passes ?? [];
}

/** Whether the segment plays any bar more than once. */
export function hasRepeats(view: SegmentView): boolean {
  return view.bars.some((b) => b.passes.length > 1);
}

/**
 * The slip for a click, or why there is none. A pass is recorded only for
 * bars the segment plays more than once.
 */
export function slipAt(view: SegmentView, spot: ScoreSpot, kind: SlipKind, pass: number): Slip | string {
  const passes = passesOf(view, spot.bar);
  if (passes.length === 0) return `Bar ${spot.bar} is not part of this segment.`;
  const slip: Slip = { kind, bar: spot.bar };
  if (spot.beat !== undefined) slip.beat = Math.round(spot.beat * 1000) / 1000;
  if (passes.length > 1) {
    if (!passes.includes(pass)) return `The segment does not play bar ${spot.bar} on pass ${pass}.`;
    slip.pass = pass;
  }
  return slip;
}

export function fmtBeat(b: number): string {
  return String(Math.round(b * 1000) / 1000);
}

export function describeSlip(s: Slip): string {
  const what = SLIP_KINDS.find((k) => k.kind === s.kind)?.label ?? s.kind;
  let where = `bar ${s.bar}`;
  if (s.beat !== undefined) where += ` beat ${fmtBeat(s.beat)}`;
  if (s.pass !== undefined) where += ` (pass ${s.pass})`;
  return `${what}, ${where}`;
}

/** Add a slip unless the same one is already there. */
export function addSlip(slips: Slip[], s: Slip): Slip[] {
  const same = (a: Slip) => a.kind === s.kind && a.bar === s.bar && a.beat === s.beat && a.pass === s.pass;
  return slips.some(same) ? slips : [...slips, s];
}
