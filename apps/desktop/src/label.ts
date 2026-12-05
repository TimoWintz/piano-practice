// The player's own judgement of a take, given before the report: a grade
// and the slips they noticed, placed by clicking the score.

import { pitchName } from "./keys";
import type { Hand, Rating, SegmentView, Slip, SlipKind } from "./types";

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
  /** The note clicked, if any. */
  note?: { id: number; pitch: number; hand: Hand };
}

/** The note a slip was placed on, as the label panel shows it. */
export interface SlipNote {
  id: number;
  name: string;
}

/**
 * A slip as the label panel holds it. The note clicked tells apart two
 * note slips at one beat, such as two notes of a chord or one in each
 * hand; it is not saved (see `toSaved`).
 */
export interface PlacedSlip extends Slip {
  note?: SlipNote;
}

const NOTE_KINDS: SlipKind[] = ["pitch", "wrong_note", "missed_note", "extra_note"];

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
export function slipAt(view: SegmentView, spot: ScoreSpot, kind: SlipKind, pass: number): PlacedSlip | string {
  const passes = passesOf(view, spot.bar);
  if (passes.length === 0) return `Bar ${spot.bar} is not part of this segment.`;
  const slip: PlacedSlip = { kind, bar: spot.bar };
  if (spot.beat !== undefined) slip.beat = Math.round(spot.beat * 1000) / 1000;
  if (passes.length > 1) {
    if (!passes.includes(pass)) return `The segment does not play bar ${spot.bar} on pass ${pass}.`;
    slip.pass = pass;
  }
  // A hesitation, stop or restart belongs to the beat, not to one note of it.
  if (spot.note && NOTE_KINDS.includes(kind)) {
    slip.note = { id: spot.note.id, name: `${spot.note.hand === "right" ? "RH" : "LH"} ${pitchName(spot.note.pitch)}` };
  }
  return slip;
}

/** The slip as it is saved, without the note it was placed on. */
export function toSaved({ note: _, ...slip }: PlacedSlip): Slip {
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
  const note = (s as PlacedSlip).note;
  return `${what}, ${where}${note ? `, ${note.name}` : ""}`;
}

/** Add a slip unless the same one is already there: the same kind at the
 * same place, on the same note. */
export function addSlip(slips: PlacedSlip[], s: PlacedSlip): PlacedSlip[] {
  const same = (a: PlacedSlip) =>
    a.kind === s.kind && a.bar === s.bar && a.beat === s.beat && a.pass === s.pass && a.note?.id === s.note?.id;
  return slips.some(same) ? slips : [...slips, s];
}
