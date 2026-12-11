import { describe, expect, it } from "vitest";
import { canRecord, capture, isFocus, saved, type Phase, type Recording } from "../src/phase";
import type { CaptureEvent, PieceView, TakeResult } from "../src/types";

const recording = (patch: Partial<Recording> = {}): Recording => ({
  kind: "recording",
  count: null,
  playing: false,
  bar: null,
  notes: 0,
  since: 1000,
  notices: [],
  wait: null,
  ...patch,
});

describe("capture", () => {
  it("starts the recording on the take's first event", () => {
    expect(capture({ kind: "starting" }, { event: "opened", input: "Piano" }, 5000)).toEqual(recording({ since: 5000 }));
  });

  it("goes through the count-in, then the bars", () => {
    let p: Phase = { kind: "starting" };
    p = capture(p, { event: "count", n: 1, i: 0, of: 3 }, 0);
    expect(p).toMatchObject({ kind: "recording", count: { n: 1, i: 0, of: 3 }, playing: false });
    p = capture(p, { event: "play", beat: null }, 0);
    expect(p).toMatchObject({ playing: true, bar: null });
    p = capture(p, { event: "bar", index: 2, measure: 6, pass: 1 }, 0);
    expect(p).toMatchObject({ playing: true, bar: 2 });
    p = capture(p, { event: "note", count: 7 }, 0);
    expect(p).toMatchObject({ notes: 7 });
  });

  it("follows a wait-mode take onset by onset, through wrong keys, to the end", () => {
    let p: Phase = { kind: "starting" };
    p = capture(p, { event: "ready" }, 0);
    p = capture(p, { event: "bar", index: 0, measure: 4, pass: 1 }, 0);
    const first: CaptureEvent = { event: "wait_for", index: 0, of: 3, bar: 0, notes: [7, 9], pitches: [48, 64], heard: [] };
    p = capture(p, first, 0);
    expect(p).toMatchObject({ playing: true, bar: 0, wait: { index: 0, of: 3 } });
    // A wrong key, and a key of the chord, change nothing shown on the strip.
    const before = p;
    expect(capture(p, { event: "wrong_key", pitch: 50, index: 0 }, 0)).toBe(before);
    expect(capture(p, { ...first, heard: [64] }, 0)).toBe(before);
    p = capture(p, { ...first, index: 1, notes: [11], pitches: [67] }, 0);
    expect(p).toMatchObject({ wait: { index: 1, of: 3 } });
    p = capture(p, { event: "completed" }, 0);
    expect(p).toMatchObject({ kind: "recording", wait: { index: 3, of: 3 } });
    expect(capture(p, { event: "completed" }, 0)).toBe(p);
    expect(capture(p, { event: "end" }, 0)).toEqual({ kind: "saving", notices: [] });
  });

  it("changes nothing for events that show nothing", () => {
    const p = recording({ playing: true, notes: 3 });
    for (const e of [
      { event: "click_output", output: "Piano" },
      { event: "tick", n: 2 },
      { event: "ready" },
      { event: "note", count: 3 },
    ] as const) {
      expect(capture(p, e, 0)).toBe(p);
    }
    expect(capture({ kind: "ready" }, { event: "end" }, 0)).toEqual({ kind: "ready" });
  });

  it("does not change the phase it is given", () => {
    const p = recording();
    const before = JSON.stringify(p);
    capture(p, { event: "no_click_output", reason: "no output" }, 0);
    capture(p, { event: "count", n: 1, i: 0, of: 2 }, 0);
    expect(JSON.stringify(p)).toBe(before);
  });

  it("keeps notices through to grading", () => {
    let p: Phase = recording();
    p = capture(p, { event: "no_click_output", reason: "no output" }, 0);
    p = capture(p, { event: "end" }, 0);
    expect(p).toEqual({ kind: "saving", notices: ["No clicks: no output. Count on screen."] });
    p = capture(p, { event: "echoes_removed", count: 4 }, 0);
    expect(p).toEqual({ kind: "saving", notices: ["No clicks: no output. Count on screen.", "4 clicks echoed back by the piano were left out."] });
    expect(capture(p, { event: "note", count: 9 }, 0)).toBe(p);
  });
});

describe("saved", () => {
  it("hands a running take over to grading, with its notices", () => {
    expect(saved({ kind: "starting" })).toEqual({ kind: "saving", notices: [] });
    expect(saved(recording({ notices: ["x"] }))).toEqual({ kind: "saving", notices: ["x"] });
    const p: Phase = { kind: "saving", notices: [] };
    expect(saved(p)).toBe(p);
  });
});

describe("phases", () => {
  it("say when a take is under way, and when one can start", () => {
    const preview = { kind: "preview", piece: {} as PieceView, segment: null } as const;
    const report = { kind: "report", result: {} as TakeResult, saved: null, review: null, draft: { open: false, comment: "", saving: false, saved: null } } as const;
    const all: Phase[] = [{ kind: "empty" }, preview, { kind: "ready" }, { kind: "starting" }, recording(), { kind: "saving", notices: [] }, report];
    expect(all.filter(isFocus).map((p) => p.kind)).toEqual(["starting", "recording", "saving"]);
    // Record again from a report, but not from a piece not added yet.
    expect(all.filter(canRecord).map((p) => p.kind)).toEqual(["ready", "report"]);
  });
});
