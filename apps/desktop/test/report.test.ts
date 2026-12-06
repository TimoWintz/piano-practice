import { describe, expect, it } from "vitest";
import fixtures from "./fixtures.json";
import { tempoLines, tempoView } from "../src/report";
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

  it("breaks the tempo line where the player hesitated", () => {
    const e = copy(evals[1]);
    const at = e.alignment.groups[8].position;
    e.findings.push({ kind: "hesitation", position: at, gap_ms: 900, expected_ms: 300, excess_ms: 600, excess_quarters: 1 });
    const v = tempoView(e)!;
    expect(v.runs).toHaveLength(2);
    expect(v.runs[1][0].q).toBe(e.alignment.groups[8].onset_q);
  });

  it("shows nothing for an evaluation stored before the local tempo was kept", () => {
    const e = copy(evals[0]);
    for (const g of e.alignment.groups) {
      delete g.residual_quarters;
      delete g.local_bpm;
    }
    expect(tempoView(e)).toBeNull();
  });

  it("says how even the timing was against what Easy allows", () => {
    const e = copy(evals[0]);
    expect(tempoLines(e)[1]).toBe("Onsets 0.8% of a beat off a steady pulse on average, within the 6% Easy allows");
    e.metrics.timing_rms_quarters = 0.082;
    expect(tempoLines(e)[1]).toBe("Onsets 8.2% of a beat off a steady pulse on average; Easy needs 6% or less");
  });
});
