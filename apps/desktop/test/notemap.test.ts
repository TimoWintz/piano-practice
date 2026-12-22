// @vitest-environment jsdom
//
// Every pitched note head of every included score must be found on the
// engraved page, as the note it is. The note tables are written by the
// `practice` crate's tests (`cargo test -p practice`), which also check they
// are current; test/scores/note_ids.musicxml has the notes pitch and time
// alone cannot tell apart.

import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import createVerovioModule from "verovio/wasm";
import { VerovioToolkit } from "verovio/esm";
import { elementId, engravable, mapNotes, tagNotes } from "../src/notemap";
import type { NoteEntry } from "../src/types";

const root = join(__dirname, "../../..");
const tables = join(__dirname, "notetables");

let tk: VerovioToolkit;
beforeAll(async () => {
  tk = new VerovioToolkit(await createVerovioModule());
});
// Each score is engraved synchronously: let the worker answer vitest
// between them, or its calls time out over the whole file (a minute).
afterEach(() => new Promise((r) => setTimeout(r)));

function load(file: string): { xml: string; notes: NoteEntry[] } {
  const { score, notes } = JSON.parse(readFileSync(join(tables, file), "utf8")) as { score: string; notes: NoteEntry[] };
  return { xml: readFileSync(join(root, score), "utf8"), notes };
}

function engrave(xml: string): HTMLElement {
  tk.setOptions({ svgAdditionalAttribute: ["measure@n", "staff@n"], breaks: "auto", pageHeight: 60000, adjustPageHeight: true });
  expect(tk.loadData(engravable(xml))).toBeTruthy();
  let svg = "";
  for (let p = 1; p <= tk.getPageCount(); p++) svg += tk.renderToSVG(p);
  // For the pitch of each note.
  tk.renderToTimemap();
  const div = document.createElement("div");
  div.innerHTML = svg;
  return div;
}

/** The ids of the score's grace notes, which the note table leaves out. */
function graceIds(xml: string): string[] {
  const doc = new DOMParser().parseFromString(xml, "application/xml");
  tagNotes(doc);
  return [...doc.getElementsByTagName("note")].filter((n) => n.getElementsByTagName("grace").length).map((n) => n.id);
}

describe("note map", () => {
  for (const file of readdirSync(tables).filter((f) => f.endsWith(".json")).sort()) {
    it(file.replace(".json", ""), () => {
      const { xml, notes } = load(file);
      const div = engrave(xml);
      if (xml.includes("<beam ")) expect(div.querySelectorAll("g.beam").length).toBeGreaterThan(0);
      const map = mapNotes(notes, div);
      expect(map.unmatchedNotes).toEqual([]);
      expect(map.unmatchedEngraved.sort()).toEqual(graceIds(xml).sort());
      expect(map.toSvg.size).toBe(notes.length);
      const measureIndex = new Map([...div.querySelectorAll("g.measure")].map((m, i) => [m, i]));
      const byId = new Map([...div.querySelectorAll("g.note")].filter((g) => g.id).map((g) => [g.id, g]));
      for (const n of notes) {
        const id = map.toSvg.get(n.id)!;
        expect(tk.getMIDIValuesForElement(id).pitch).toBe(n.pitch);
        const g = byId.get(id)!;
        expect(measureIndex.get(g.closest("g.measure")!)).toBe(n.measure);
      }
    });
  }

  it("tells apart a grace note, a unison and a note on the other staff", () => {
    const { xml, notes } = load("note_ids.json");
    const map = mapNotes(notes, engrave(xml));
    // The voices' two C5s at the start, and the lower voice's C5 on the
    // upper staff at the end: three notes, three heads.
    const c5 = notes.filter((n) => n.pitch === 72).map((n) => map.toSvg.get(n.id));
    expect(new Set(c5).size).toBe(3);
    expect(map.unmatchedEngraved).toEqual([elementId(0)]);
    for (const n of notes) expect(map.toSvg.get(n.id)).toBe(elementId(n.element));
  });
});

describe("mapNotes", () => {
  const entry = (id: number, element: number): NoteEntry => ({
    id, element, measure: 0, bar: "1", staff: 1, onset_q: 0, beat: 1, pitch: 60, hand: "right", tied: false, accompaniment: false,
  });
  it("finds notes by their element, and leaves the rest unmatched", () => {
    const div = document.createElement("div");
    div.innerHTML = `<svg><g class="note" id="wn-0"></g><g class="note" id="wn-2"></g><g class="note" id="wn-5"></g></svg>`;
    const m = mapNotes([entry(0, 0), entry(1, 2), entry(2, 3)], div);
    expect(m.toSvg.get(0)).toBe("wn-0");
    expect(m.toSvg.get(1)).toBe("wn-2");
    expect(m.toNote.get("wn-2")).toBe(1);
    expect(m.unmatchedNotes).toEqual([2]);
    expect(m.unmatchedEngraved).toEqual(["wn-5"]);
  });
});
