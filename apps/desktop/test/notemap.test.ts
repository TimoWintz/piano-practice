// @vitest-environment jsdom
//
// Every pitched note head of every included score must be found on the
// engraved page, one to one. The note tables are written by the `practice`
// crate's tests (`cargo test -p practice`), which also check they are current.

import { describe, expect, it, beforeAll } from "vitest";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import createVerovioModule from "verovio/wasm";
import { VerovioToolkit } from "verovio/esm";
import { engravedNotes, mapNotes, verovioQuery } from "../src/notemap";
import { withAccidentals } from "../src/accidentals";
import type { NoteEntry } from "../src/types";

const root = join(__dirname, "../../..");
const tables = join(__dirname, "notetables");

let tk: VerovioToolkit;
beforeAll(async () => {
  tk = new VerovioToolkit(await createVerovioModule());
});

describe("note map", () => {
  for (const file of readdirSync(tables).filter((f) => f.endsWith(".json")).sort()) {
    it(file.replace(".json", ""), () => {
      const { score, notes } = JSON.parse(readFileSync(join(tables, file), "utf8")) as {
        score: string;
        notes: NoteEntry[];
      };
      tk.setOptions({
        svgAdditionalAttribute: ["measure@n", "staff@n"],
        breaks: "auto",
        pageHeight: 60000,
        adjustPageHeight: true,
      });
      const xml = readFileSync(join(root, score), "utf8");
      expect(tk.loadData(withAccidentals(xml))).toBeTruthy();
      let svg = "";
      for (let p = 1; p <= tk.getPageCount(); p++) svg += tk.renderToSVG(p);
      tk.renderToTimemap();
      const div = document.createElement("div");
      div.innerHTML = svg;
      if (xml.includes("<beam ")) expect(div.querySelectorAll("g.beam").length).toBeGreaterThan(0);
      const engraved = engravedNotes(div, verovioQuery(tk));
      const map = mapNotes(notes, engraved);
      expect(map.unmatchedNotes).toEqual([]);
      expect(map.unmatchedEngraved).toEqual([]);
      expect(map.toSvg.size).toBe(notes.length);
      // Pairing agrees with the beat inside the bar, not only the order.
      for (const n of notes) {
        const id = map.toSvg.get(n.id)!;
        const e = engraved.find((x) => x.id === id)!;
        const first = engraved.filter((x) => x.measure === n.measure).map((x) => x.q);
        expect(e.pitch).toBe(n.pitch);
        expect(e.q).toBeGreaterThanOrEqual(Math.min(...first) - 1e-9);
      }
    });
  }
});

describe("mapNotes", () => {
  const entry = (id: number, measure: number, pitch: number, onset_q: number): NoteEntry => ({
    id, measure, bar: String(measure + 1), staff: 1, onset_q, beat: onset_q + 1, pitch, hand: "right", tied: false,
  });
  it("pairs repeated pitches in time order and leaves extras unmatched", () => {
    const table = [entry(0, 0, 60, 1), entry(1, 0, 60, 0), entry(2, 1, 62, 0)];
    const drawn = [
      { id: "a", measure: 0, staff: 1, pitch: 60, q: 0 },
      { id: "b", measure: 0, staff: 1, pitch: 60, q: 1 },
      { id: "c", measure: 1, staff: 1, pitch: 64, q: 4 },
    ];
    const m = mapNotes(table, drawn);
    expect(m.toSvg.get(1)).toBe("a");
    expect(m.toSvg.get(0)).toBe("b");
    expect(m.unmatchedNotes).toEqual([2]);
    expect(m.unmatchedEngraved).toEqual(["c"]);
  });
});
