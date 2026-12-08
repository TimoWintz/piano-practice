import { describe, expect, it } from "vitest";
import fixtures from "./fixtures.json";
import { tempoLines, tempoView } from "../src/report";
import { offText } from "../src/tempochart";
import type { Evaluation } from "../src/types";

const evals = (fixtures.takes as unknown as { result: { evaluation: Evaluation } }[]).map((t) => t.result.evaluation);
const copy = (e: Evaluation): Evaluation => JSON.parse(JSON.stringify(e));

describe("the tempo of a take", () => {
  it("draws every onset the evenness was measured on, and finds the most uneven", () => {
    for (const e of evals) {
      const v = tempoView(e)!;
      const timed = e.alignment.groups.filter((g) => g.residual_quarters != null);
      expect(v.offsets).toHaveLength(timed.length);
      expect(v.runs.flat()).toHaveLength(timed.length);
      expect(v.worst?.position).toEqual(e.metrics.timing_max_at);
      expect(v.band).toBe(0.06);
      expect(v.bars[0].q).toBe(v.span[0]);
    }
  });

  it("breaks the tempo line where the evaluator fitted the tempo afresh", () => {
    // After a stop, a hesitation or a restart: the restart reports no gap
    // of its own, so only the evaluator's mark says where the line breaks.
    const e = copy(evals[1]);
    e.alignment.groups[8].run_start = true;
    const v = tempoView(e)!;
    expect(v.runs).toHaveLength(2);
    expect(v.runs[1][0].q).toBe(e.alignment.groups[8].onset_q);
  });

  it("shows on the score an onset whose chord was played wrong", () => {
    const e = copy(evals[1]);
    const v0 = tempoView(e)!;
    const g = v0.worst!.group;
    for (const n of e.alignment.notes) if (n.group === g) n.status = "wrong";
    const v = tempoView(e)!;
    expect(v.worst!.group).toBe(g);
    expect(v.worst!.noteId).toBe(e.alignment.notes.find((n) => n.group === g)!.occurrence.note);
  });

  it("shows nothing for an evaluation stored before the local tempo was kept", () => {
    const e = copy(evals[0]);
    for (const g of e.alignment.groups) {
      delete g.residual_quarters;
      delete g.local_bpm;
    }
    expect(tempoView(e)).toBeNull();
  });

  it("names an onset right on the pulse without a share of a quarter note", () => {
    const p = tempoView(copy(evals[1]))!.offsets[0];
    expect(offText({ ...p, off: 0 })).toBe("bar 1 beat 1: on the pulse");
    expect(offText({ ...p, off: -0.12 })).toBe("bar 1 beat 1: 12% of a quarter note early");
  });

  it("says how even the timing was against what Easy allows", () => {
    const e = copy(evals[0]);
    expect(tempoLines(e)[1]).toBe("Onsets 0.8% of a quarter note off a steady pulse on average, within the 6% Easy allows");
    e.metrics.timing_rms_quarters = 0.082;
    expect(tempoLines(e)[1]).toBe("Onsets 8.2% of a quarter note off a steady pulse on average; Easy needs 6% or less");
  });
});
