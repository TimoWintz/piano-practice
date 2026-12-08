// Hand and tempo variants: each segment comes as both hands, right hand and
// left hand, at 60, 80 and 100 % of its target tempo. Each variant is an
// item of its own that points at its segment (practice::variants); the
// practice panel shows them as two rows of buttons, hands and speed.

import type { Hands, SegmentSummary } from "./types";

export const HAND_ROWS: Hands[] = ["both", "right", "left"];
export const TEMPO_COLUMNS = [60, 80, 100];

const HAND_NAME: Record<Hands, string> = { both: "Both hands", right: "Right hand", left: "Left hand" };

export function handsOf(s: { hands?: Hands }): Hands {
  return s.hands ?? "both";
}

export function percentOf(s: { tempo_percent?: number }): number {
  return s.tempo_percent ?? 100;
}

/** `Right hand at 60%`, `Both hands at 80%`, `Left hand`; `null` for the base. */
export function variantLabel(s: { hands?: Hands; tempo_percent?: number }): string | null {
  const hands = handsOf(s);
  const pct = percentOf(s);
  if (hands === "both" && pct === 100) return null;
  return pct === 100 ? HAND_NAME[hands] : `${HAND_NAME[hands]} at ${pct}%`;
}

export function handName(hands: Hands): string {
  return HAND_NAME[hands];
}

/** A segment and its variants: the same bars of the same score. */
export interface SegmentGroup {
  key: string;
  /** Both hands at full tempo, else the first variant listed. */
  base: SegmentSummary;
  variants: SegmentSummary[];
}

/** The segment a variant was made from; summaries without the link (the
 * browser preview's) fall back on the bars they share. */
function groupKey(s: SegmentSummary): string {
  if (s.parent_id !== undefined) return `i${s.parent_id ?? s.id}`;
  return s.unfolded_start !== undefined && s.unfolded_end !== undefined ? `u${s.unfolded_start}-${s.unfolded_end}` : `s${s.spec}`;
}

/** Group a piece's segments, in the order their first one is listed. */
export function groupSegments(segments: SegmentSummary[]): SegmentGroup[] {
  const groups = new Map<string, SegmentGroup>();
  for (const s of segments) {
    const key = groupKey(s);
    let g = groups.get(key);
    if (!g) {
      g = { key, base: s, variants: [] };
      groups.set(key, g);
    }
    g.variants.push(s);
    if (variantLabel(s) === null && variantLabel(g.base) !== null) g.base = s;
  }
  return [...groups.values()];
}

/** The variant with these hands and tempo, if the group has one. */
export function variantAt(g: SegmentGroup, hands: Hands, pct: number): SegmentSummary | undefined {
  return g.variants.find((v) => handsOf(v) === hands && percentOf(v) === pct);
}

/** Takes across the group, and the grade of the one played last. */
export function groupProgress(g: SegmentGroup): { takes: number; last: string | null } {
  let takes = 0;
  let latest: SegmentSummary | null = null;
  for (const v of g.variants) {
    takes += v.takes;
    if (v.last_take != null && (latest?.last_take == null || v.last_take > latest.last_take)) latest = v;
  }
  // Older summaries without take ids: fall back to the base.
  return { takes, last: latest ? latest.last : g.base.last };
}
