import { describe, expect, it } from "vitest";
import { groupProgress, groupSegments, variantAt, variantLabel } from "../src/variants";
import type { SegmentSummary } from "../src/types";

const seg = (id: number, start: number, hands: "both" | "right" | "left", pct: number, extra: Partial<SegmentSummary> = {}): SegmentSummary => ({
  id,
  name: `s${id}`,
  spec: `${start + 1}-${start + 4}`,
  target_bpm: Math.round((100 * pct) / 100),
  hands,
  tempo_percent: pct,
  unfolded_start: start,
  unfolded_end: start + 3,
  takes: 0,
  last_take: null,
  last: null,
  ...extra,
}) as SegmentSummary;

describe("hand and tempo variants", () => {
  it("names variants, leaving the base unnamed", () => {
    expect(variantLabel({})).toBeNull();
    expect(variantLabel({ hands: "right", tempo_percent: 100 })).toBe("Right hand");
    expect(variantLabel({ hands: "both", tempo_percent: 60 })).toBe("Both hands at 60%");
  });

  it("groups a segment's variants under its base, in library order", () => {
    const groups = groupSegments([seg(1, 0, "both", 100), seg(2, 4, "both", 100), seg(3, 0, "right", 60), seg(4, 4, "left", 80), seg(5, 0, "both", 60)]);
    expect(groups.map((g) => g.base.id)).toEqual([1, 2]);
    expect(groups[0].variants.map((v) => v.id)).toEqual([1, 3, 5]);
    expect(variantAt(groups[0], "right", 60)?.id).toBe(3);
    expect(variantAt(groups[0], "left", 60)).toBeUndefined();
  });

  it("groups by the segment a variant was made from, not by its bars", () => {
    // A chain over the same bars as a segment is an item of its own.
    const groups = groupSegments([
      seg(1, 0, "both", 100, { parent_id: null }),
      seg(2, 0, "both", 100, { parent_id: null, item_type: "chain" }),
      seg(3, 0, "right", 60, { parent_id: 1 }),
    ]);
    expect(groups.map((g) => [g.base.id, g.variants.map((v) => v.id)])).toEqual([
      [1, [1, 3]],
      [2, [2]],
    ]);
  });

  it("counts takes across variants and shows the grade of the last one played", () => {
    const [g] = groupSegments([
      seg(1, 0, "both", 100, { takes: 1, last_take: 4, last: "hard" }),
      seg(2, 0, "right", 60, { takes: 2, last_take: 7, last: "good" }),
      seg(3, 0, "left", 60, { takes: 1, last_take: 5, last: "again" }),
    ]);
    expect(groupProgress(g)).toEqual({ takes: 4, last: "good" });
  });

  it("reads summaries from before variants as one base each", () => {
    const old = { id: 9, name: "x", spec: "1-4", target_bpm: 90, takes: 2, last: "easy" } as SegmentSummary;
    const [g] = groupSegments([old]);
    expect(g.base).toBe(old);
    expect(groupProgress(g)).toEqual({ takes: 2, last: "easy" });
  });
});
