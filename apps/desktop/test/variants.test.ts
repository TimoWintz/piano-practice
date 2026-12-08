import { describe, expect, it } from "vitest";
import { variantAt } from "../src/variants";
import type { SegmentGroup, SegmentSummary } from "../src/types";

const seg = (id: number, hands: "both" | "right" | "left", pct: number): SegmentSummary => ({
  id,
  item_type: "segment",
  parent_id: id === 1 ? null : 1,
  name: `s${id}`,
  spec: "1-4",
  target_bpm: pct,
  hands,
  tempo_percent: pct,
  unfolded_start: 0,
  unfolded_end: 3,
  takes: 0,
  last_take: null,
  last: null,
});

describe("hand and tempo variants", () => {
  it("finds a group's variant by hands and tempo", () => {
    const g: SegmentGroup = { id: 1, spec: "1-4", variants: [seg(1, "both", 100), seg(3, "right", 60)], takes: 0, last: null };
    expect(variantAt(g, "right", 60)?.id).toBe(3);
    expect(variantAt(g, "left", 60)).toBeUndefined();
  });
});
