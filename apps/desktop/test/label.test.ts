import { describe, expect, it } from "vitest";
import { fixtureViews } from "./fixtureviews";
import { addSlip, describeSlip, hasRepeats, slipAt, toSaved } from "../src/label";

const views = fixtureViews();
const bars58 = views.find((v) => v.spec === "5-8")!;
const repeat = views.find((v) => v.name === "Repeat with endings")!;

describe("slips placed on the score", () => {
  it("records the bar and beat of a clicked note, without a pass outside repeats", () => {
    expect(hasRepeats(bars58)).toBe(false);
    const s = slipAt(bars58, { bar: "6", beat: 1 }, "wrong_note", 1);
    expect(s).toEqual({ kind: "wrong_note", bar: "6", beat: 1 });
    expect(describeSlip(s as never)).toBe("Wrong note, bar 6 beat 1");
  });

  it("asks which time through for a repeated bar", () => {
    expect(hasRepeats(repeat)).toBe(true);
    expect(slipAt(repeat, { bar: "2", beat: 2 }, "pitch", 2)).toEqual({ kind: "pitch", bar: "2", beat: 2, pass: 2 });
    expect(slipAt(repeat, { bar: "2" }, "hesitation", 3)).toMatch(/does not play bar 2 on pass 3/);
  });

  it("refuses bars outside the segment and does not add a slip twice", () => {
    expect(slipAt(bars58, { bar: "12" }, "stop", 1)).toMatch(/not part of this segment/);
    const s = slipAt(bars58, { bar: "7" }, "stop", 1) as never;
    expect(addSlip(addSlip([], s), s)).toHaveLength(1);
  });

  it("keeps note slips on two notes of one beat apart, and saves them without the note", () => {
    const rh = slipAt(bars58, { bar: "6", beat: 1, note: { id: 10, pitch: 76, hand: "right" } }, "wrong_note", 1) as never;
    const lh = slipAt(bars58, { bar: "6", beat: 1, note: { id: 11, pitch: 43, hand: "left" } }, "wrong_note", 1) as never;
    const slips = addSlip(addSlip(addSlip([], rh), lh), rh);
    expect(slips.map(describeSlip)).toEqual(["Wrong note, bar 6 beat 1, RH E5", "Wrong note, bar 6 beat 1, LH G2"]);
    expect(slips.map(toSaved)).toEqual([
      { kind: "wrong_note", bar: "6", beat: 1 },
      { kind: "wrong_note", bar: "6", beat: 1 },
    ]);
  });

  it("places a hesitation on the beat, whichever note of it is clicked", () => {
    const a = slipAt(bars58, { bar: "6", beat: 1, note: { id: 10, pitch: 76, hand: "right" } }, "hesitation", 1) as never;
    const b = slipAt(bars58, { bar: "6", beat: 1, note: { id: 11, pitch: 43, hand: "left" } }, "hesitation", 1) as never;
    expect(a).toEqual({ kind: "hesitation", bar: "6", beat: 1 });
    expect(addSlip(addSlip([], a), b)).toHaveLength(1);
  });
});
