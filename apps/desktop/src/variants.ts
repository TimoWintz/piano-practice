// Hand and tempo variants: each segment comes as both hands, right hand and
// left hand, at 60, 80 and 100 % of its target tempo. Each variant is an
// item of its own that points at its segment (practice::variants); the
// backend groups them (practice::app::SegmentGroup), and the practice panel
// shows a group as two rows of buttons, hands and speed.

import type { Hands, SegmentGroup, SegmentSummary } from "./types";

export const HAND_ROWS: Hands[] = ["both", "right", "left"];
export const TEMPO_COLUMNS = [60, 80, 100];

const HAND_NAME: Record<Hands, string> = { both: "Both hands", right: "Right hand", left: "Left hand" };

export function handName(hands: Hands): string {
  return HAND_NAME[hands];
}

/** The variant with these hands and tempo, if the group has one. */
export function variantAt(g: SegmentGroup, hands: Hands, pct: number): SegmentSummary | undefined {
  return g.variants.find((v) => v.hands === hands && v.tempo_percent === pct);
}
