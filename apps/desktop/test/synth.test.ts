import { describe, expect, it } from "vitest";
import { frequency, parseNote } from "../src/synth";

describe("window synth", () => {
  it("reads note-ons and note-offs", () => {
    expect(parseNote([0x90, 60, 80])).toEqual({ on: true, pitch: 60, velocity: 80 });
    expect(parseNote([0x80, 60, 0])).toEqual({ on: false, pitch: 60, velocity: 0 });
    expect(parseNote([0x90, 60, 0])?.on).toBe(false); // velocity 0 is an off
    expect(parseNote([0xb0, 64, 127])).toBeNull(); // the pedal
    expect(parseNote([0x90, 60])).toBeNull();
  });

  it("tunes A4 to 440 Hz", () => {
    expect(frequency(69)).toBe(440);
    expect(frequency(81)).toBeCloseTo(880);
    expect(frequency(60)).toBeCloseTo(261.63, 2);
  });
});
