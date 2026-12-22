// @vitest-environment jsdom
//
// The starter repertoire's MusicXML gives each pitch's <alter> but no
// <accidental>, and Verovio prints only the latter: the accidentals must be
// worked out before engraving, or a C sharp is drawn as a C.

import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import createVerovioModule from "verovio/wasm";
import { VerovioToolkit } from "verovio/esm";
import { keyAlter, withAccidentals } from "../src/accidentals";

const root = join(__dirname, "../../..");

function note(step: string, alter: number, opts: { staff?: number; chord?: boolean; tieStop?: boolean; dur?: number } = {}) {
  return (
    "<note>" + (opts.chord ? "<chord/>" : "") +
    `<pitch><step>${step}</step>${alter ? `<alter>${alter}</alter>` : ""}<octave>4</octave></pitch>` +
    `<duration>${opts.dur ?? 1}</duration>` + (opts.tieStop ? '<tie type="stop"/>' : "") +
    `<voice>1</voice><type>quarter</type><staff>${opts.staff ?? 1}</staff>` +
    (opts.tieStop ? '<notations><tied type="stop"/></notations>' : "") + "</note>"
  );
}

function score(fifths: number, ...measures: string[]) {
  return (
    '<?xml version="1.0"?><score-partwise version="4.0"><part-list><score-part id="P1"><part-name>P</part-name></score-part></part-list><part id="P1">' +
    measures.map((m, i) =>
      `<measure number="${i + 1}">` +
      (i === 0 ? `<attributes><divisions>1</divisions><key><fifths>${fifths}</fifths></key><staves>2</staves></attributes>` : "") +
      m + "</measure>").join("") +
    "</part></score-partwise>"
  );
}

/** The accidental written on each note, in file order ("" for none). */
function written(xml: string): string[] {
  const doc = new DOMParser().parseFromString(xml, "application/xml");
  return [...doc.getElementsByTagName("note")].map((n) => n.getElementsByTagName("accidental")[0]?.textContent ?? "");
}

describe("keyAlter", () => {
  it("follows the order of sharps and flats", () => {
    expect(["F", "C", "G"].map((s) => keyAlter(s, 2))).toEqual([1, 1, 0]);
    expect(["B", "E", "A", "F"].map((s) => keyAlter(s, -3))).toEqual([-1, -1, -1, 0]);
    expect(keyAlter("F", 0)).toBe(0);
  });
});

describe("withAccidentals", () => {
  it("writes an accidental once per bar, and a natural to cancel it", () => {
    const xml = score(0, note("C", 1) + note("C", 1) + note("C", 0), note("C", 1));
    expect(written(withAccidentals(xml))).toEqual(["sharp", "", "natural", "sharp"]);
  });

  it("follows the key signature", () => {
    const xml = score(1, note("F", 1) + note("F", 0) + note("B", -1) + note("B", -1));
    expect(written(withAccidentals(xml))).toEqual(["", "natural", "flat", ""]);
  });

  it("keeps each staff's accidentals to itself", () => {
    const xml = score(0, note("C", 1) + "<backup><duration>1</duration></backup>" + note("C", 1, { staff: 2 }));
    expect(written(withAccidentals(xml))).toEqual(["sharp", "sharp"]);
  });

  it("goes by time, not by the order of the voices in the file", () => {
    // Voice 1 has C sharp on beat 2; voice 2, written after it, C sharp on beat 1.
    const xml = score(0,
      '<forward><duration>1</duration></forward>' + note("C", 1) +
      "<backup><duration>2</duration></backup>" + note("C", 1));
    expect(written(withAccidentals(xml))).toEqual(["", "sharp"]);
  });

  it("writes none on a tied note's continuation, and restates the accidental after a barline", () => {
    const crossBar = score(0, note("C", 1), note("C", 1, { tieStop: true }) + note("C", 1));
    expect(written(withAccidentals(crossBar))).toEqual(["sharp", "", "sharp"]);
    const sameBar = score(0, note("C", 1) + note("C", 1, { tieStop: true }) + note("C", 1));
    expect(written(withAccidentals(sameBar))).toEqual(["sharp", "", ""]);
  });

  const marked = (n: string, acc: string) => n.replace("<staff>", `<accidental>${acc}</accidental><staff>`);

  it("leaves a file that writes all its accidentals as it is", () => {
    const xml = score(0, marked(note("C", 1), "sharp") + note("C", 1) + marked(note("D", 1), "sharp"));
    expect(withAccidentals(xml)).toBe(xml);
  });

  it("fills in the accidentals a file leaves out beside those it writes", () => {
    // Only a cautionary natural is written; the sharps are left out.
    const xml = score(0, note("C", 1) + note("D", 1), marked(note("C", 0), "natural") + note("F", 1));
    expect(written(withAccidentals(xml))).toEqual(["sharp", "sharp", "natural", "sharp"]);
  });

  it("lets a written accidental hold for the rest of the bar", () => {
    const xml = score(0, marked(note("C", 1), "sharp") + note("C", 1) + note("C", 0));
    expect(written(withAccidentals(xml))).toEqual(["sharp", "", "natural"]);
  });

  it("writes a natural against the key signature in a file without <alter>", () => {
    const xml = score(1, note("F", 0) + note("G", 0));
    expect(written(withAccidentals(xml))).toEqual(["natural", ""]);
  });

  it("prints the sharp in Clementi Sonatina, bar 6, and the flats in bar 17", async () => {
    const xml = readFileSync(join(root, "repertoire/scores/clementi-sonatina-op36-1.musicxml"), "utf8");
    const tk = new VerovioToolkit(await createVerovioModule());
    tk.setOptions({ svgAdditionalAttribute: ["measure@n"], breaks: "none" });
    const accidentalsIn = (svg: string, bar: string) => {
      const div = document.createElement("div");
      div.innerHTML = svg;
      // Verovio keeps an empty group for an accidental it does not draw.
      return div.querySelectorAll(`g.measure[data-n="${bar}"] g.accid use`).length;
    };
    expect(tk.loadData(xml)).toBeTruthy();
    expect(accidentalsIn(tk.renderToSVG(1), "6")).toBe(0);
    expect(tk.loadData(withAccidentals(xml))).toBeTruthy();
    const svg = tk.renderToSVG(1);
    expect(accidentalsIn(svg, "6")).toBe(1);
    expect(accidentalsIn(svg, "5")).toBe(0);
    // Bar 17's E flats, as the source spells them: flats, not sharps.
    const div = document.createElement("div");
    div.innerHTML = svg;
    const glyphs = [...div.querySelectorAll('g.measure[data-n="17"] g.accid use')]
      .map((u) => u.getAttribute("xlink:href")?.slice(1, 5));
    expect(glyphs).toEqual(["E260", "E260"]);
  });
});
