import { describe, expect, it } from "vitest";
import fixtures from "./fixtures.json";
import { addSlip, describeSlip, hasRepeats, slipAt } from "../src/label";
import type { SegmentView } from "../src/types";

const views = fixtures.segments as unknown as SegmentView[];
const bach58 = views.find((v) => v.spec === "5-8")!;
const repeat = views.find((v) => v.name === "Repeat with endings")!;

describe("slips placed on the score", () => {
  it("records the bar and beat of a clicked note, without a pass outside repeats", () => {
    expect(hasRepeats(bach58)).toBe(false);
    const s = slipAt(bach58, { bar: "6", beat: 1 }, "wrong_note", 1);
    expect(s).toEqual({ kind: "wrong_note", bar: "6", beat: 1 });
    expect(describeSlip(s as never)).toBe("Wrong note, bar 6 beat 1");
  });

  it("asks which time through for a repeated bar", () => {
    expect(hasRepeats(repeat)).toBe(true);
    expect(slipAt(repeat, { bar: "2", beat: 2 }, "pitch", 2)).toEqual({ kind: "pitch", bar: "2", beat: 2, pass: 2 });
    expect(slipAt(repeat, { bar: "2" }, "hesitation", 3)).toMatch(/does not play bar 2 on pass 3/);
  });

  it("refuses bars outside the segment and does not add a slip twice", () => {
    expect(slipAt(bach58, { bar: "12" }, "stop", 1)).toMatch(/not part of this segment/);
    const s = slipAt(bach58, { bar: "7" }, "stop", 1) as never;
    expect(addSlip(addSlip([], s), s)).toHaveLength(1);
  });
});
