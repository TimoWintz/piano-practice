// A take's results: what to draw on the score, and the findings as a list
// that opens with how it went and talks about the sound.

import type { Marker, NoteMark, NoteMarkStatus } from "./score";
import type { Evaluation, Finding, GroupTiming, Position, SegmentView } from "./types";
import { fmtBeat } from "./label";

const NAMES = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
export function pitchName(p: number): string {
  return `${NAMES[p % 12]}${Math.floor(p / 12) - 1}`;
}

export function fmtPosition(p: Position): string {
  return `bar ${p.bar} beat ${fmtBeat(p.beat)}${p.repeated ? ` (pass ${p.pass})` : ""}`;
}

const RANK: Record<NoteMarkStatus, number> = { wrong: 3, missed: 2, unplayed: 1 };

/** Notes to colour and markers to draw for an evaluation. */
export function resultsOnScore(view: SegmentView, e: Evaluation): { marks: NoteMark[]; markers: Marker[] } {
  const repeated = new Set(view.bars.filter((b) => b.passes.length > 1).map((b) => b.measure));
  const byNote = new Map<number, { status: NoteMarkStatus; lines: string[] }>();
  const measureOf = new Map(view.notes.map((n) => [n.id, n.measure]));
  for (const a of e.alignment.notes) {
    if (a.status === "correct") continue;
    const status = a.status as NoteMarkStatus;
    const pass = repeated.has(measureOf.get(a.occurrence.note) ?? -1) ? `pass ${a.occurrence.pass}: ` : "";
    const line =
      status === "wrong"
        ? `${pass}played ${pitchName(a.played_pitch ?? 0)} instead of ${pitchName(a.written)}`
        : status === "missed"
          ? `${pass}${pitchName(a.written)} not played`
          : `${pass}not reached`;
    const cur = byNote.get(a.occurrence.note);
    if (!cur) byNote.set(a.occurrence.note, { status, lines: [line] });
    else {
      cur.lines.push(line);
      if (RANK[status] > RANK[cur.status]) cur.status = status;
    }
  }
  const marks = [...byNote].map(([noteId, m]) => ({ noteId, status: m.status, title: m.lines.join("\n") }));

  const markers: Marker[] = [];
  e.findings.forEach((f, i) => {
    const measure = view.unfolded[f.position.unfolded_measure];
    const base = { key: `f${i}`, measure, beat: f.position.beat };
    switch (f.kind) {
      case "extra_note":
        markers.push({ ...base, kind: "extra", text: `+${pitchName(f.played)}`, title: findingText(f) });
        break;
      case "hesitation":
        markers.push({ ...base, kind: "hesitation", text: "pause", title: findingText(f) });
        break;
      case "stop":
        markers.push({ ...base, kind: "stop", text: "stop", title: findingText(f) });
        break;
      case "restart":
        markers.push({ ...base, kind: "restart", text: "restart", title: findingText(f) });
        break;
    }
  });
  return { marks, markers };
}

/** One finding in words, without its position. */
export function findingText(f: Finding): string {
  switch (f.kind) {
    case "wrong_note":
      return `played ${pitchName(f.played)} instead of ${pitchName(f.written)}`;
    case "missed_note":
      return `${pitchName(f.written)} not played`;
    case "extra_note":
      return `extra ${pitchName(f.played)}`;
    case "hesitation":
      return `hesitation: ${Math.round(f.excess_ms)} ms (${quarters(f.excess_quarters)}) longer than written`;
    case "stop":
      return f.gap_ms !== null ? `stopped for ${(f.gap_ms / 1000).toFixed(1)} s, then went on` : "stopped here; the rest was not played";
    case "restart":
      return `went back here at ${(f.t_ms / 1000).toFixed(1)} s and started again (${f.notes} notes played twice)`;
  }
}

export function findingHand(f: Finding): string {
  return "hand" in f ? (f.hand === "right" ? "RH" : "LH") : "";
}

/** Where to look on the score for a finding. */
export function findingTarget(f: Finding, i: number): { noteId?: number; markerKey?: string } {
  if (f.kind === "wrong_note" || f.kind === "missed_note") return { noteId: f.occurrence.note };
  return { markerKey: `f${i}` };
}

/** `1.0 quarter note`, `0.6 quarter notes`: the evaluator measures time in
 * quarters whatever the meter, so a "beat" would be wrong in 6/8 or 2/2. */
export function quarters(x: number): string {
  const t = x.toFixed(1);
  return `${t} quarter note${t === "1.0" ? "" : "s"}`;
}

export function pct(x: number): string {
  const p = x * 100;
  const t = Math.abs(p) < 9.95 ? p.toFixed(1).replace(/\.0$/, "") : p.toFixed(0);
  return `${t}%`;
}

/** `24 of 26 notes right; 1 wrong, 1 missed, 1 extra.` */
export function summaryLine(e: Evaluation): string {
  const m = e.metrics;
  const parts = [`${m.notes_correct} of ${m.notes_expected} notes right`];
  if (m.hesitations === 0 && m.stops === 0 && m.restarts === 0 && m.reached_end) parts.push("no hesitations");
  const errs: string[] = [];
  if (m.wrong) errs.push(`${m.wrong} wrong`);
  if (m.missed) errs.push(`${m.missed} missed`);
  if (m.extra) errs.push(`${m.extra} extra`);
  if (errs.length) parts.push(errs.join(", "));
  if (m.unplayed) parts.push(`${m.unplayed} not reached`);
  return parts.join("; ") + ".";
}

/** The tempo while playing, and how even the timing was against what Easy needs. */
export function tempoLines(e: Evaluation): string[] {
  const m = e.metrics;
  const out: string[] = [];
  if (m.playing_bpm !== null && m.effective_bpm !== null) {
    let s = `${m.playing_bpm.toFixed(0)} bpm while playing, ${pct(m.playing_bpm / m.target_bpm)} of the ${m.target_bpm.toFixed(0)} bpm target`;
    if (Math.abs(m.playing_bpm - m.effective_bpm) >= 0.5) s += `; ${m.effective_bpm.toFixed(0)} bpm with pauses`;
    out.push(s);
  } else {
    out.push("Too few notes to measure the tempo.");
  }
  if (m.timing_rms_quarters !== null) {
    const limit = e.thresholds?.easy_max_timing_rms_quarters;
    let s = `Onsets ${pct(m.timing_rms_quarters)} of a quarter note off a steady pulse on average`;
    if (limit !== undefined) s += m.timing_rms_quarters <= limit ? `, within the ${pct(limit)} Easy allows` : `; Easy needs ${pct(limit)} or less`;
    out.push(s);
  }
  return out;
}

/** How the hands lined up, for the details. */
export function detailLines(e: Evaluation): string[] {
  const m = e.metrics;
  return m.hand_sync_mean_abs_ms !== null ? [`Hands together within ${m.hand_sync_mean_abs_ms.toFixed(0)} ms on average`] : [];
}

export interface OffsetPoint {
  /** Quarters from the start of the segment. */
  q: number;
  /** Quarter notes ahead (negative) or behind (positive) the local pulse. */
  off: number;
  group: number;
  position: Position;
  /** A note of the chord, to show on the score. */
  noteId: number | null;
}

export interface TempoView {
  /** The local tempo along the take, broken at stops, hesitations and restarts. */
  runs: { q: number; bpm: number }[][];
  offsets: OffsetPoint[];
  /** Where each bar's first onset falls. */
  bars: { q: number; label: string }[];
  span: [number, number];
  targetBpm: number;
  /** The average offset Easy allows, in quarter notes. */
  band: number | null;
  rms: number | null;
  worst: OffsetPoint | null;
}

/** The tempo and evenness of a take, ready to draw; null without timing to show. */
export function tempoView(e: Evaluation): TempoView | null {
  const groups: GroupTiming[] = e.alignment.groups ?? [];
  const timed = groups.filter((g) => g.t_ms !== null && g.residual_quarters != null && g.local_bpm != null);
  if (!timed.length) return null;
  // A note of each timed chord to show on the score: a right one if there
  // is one, else a wrong one, which was timed as well.
  const noteOf = new Map<number, number>();
  for (const status of ["correct", "wrong"])
    for (const n of e.alignment.notes) if (n.status === status && !noteOf.has(n.group)) noteOf.set(n.group, n.occurrence.note);

  const runs: TempoView["runs"] = [];
  let run: TempoView["runs"][number] = [];
  for (const g of groups) {
    if (g.t_ms === null) continue;
    if (run.length && g.run_start) {
      runs.push(run);
      run = [];
    }
    if (g.local_bpm != null) run.push({ q: g.onset_q, bpm: g.local_bpm });
  }
  if (run.length) runs.push(run);

  const offsets = timed.map((g) => ({
    q: g.onset_q,
    off: g.residual_quarters!,
    group: g.group,
    position: g.position,
    noteId: noteOf.get(g.group) ?? null,
  }));
  const worst = offsets.reduce((a, b) => (Math.abs(b.off) > Math.abs(a.off) ? b : a));

  const bars: TempoView["bars"] = [];
  let measure = -1;
  for (const g of groups) {
    if (g.position.unfolded_measure === measure) continue;
    measure = g.position.unfolded_measure;
    bars.push({ q: g.onset_q, label: g.position.bar });
  }
  return {
    runs,
    offsets,
    bars,
    span: [groups[0].onset_q, groups[groups.length - 1].onset_q],
    targetBpm: e.metrics.target_bpm,
    band: e.thresholds?.easy_max_timing_rms_quarters ?? null,
    rms: e.metrics.timing_rms_quarters,
    worst,
  };
}
