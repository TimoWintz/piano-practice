import { describe, expect, it } from "vitest";
import { VirtualPiano, baseFor, diagram, keyOffset, pitchName } from "../src/keys";

describe("virtual piano", () => {
  it("finds keys by their place, whatever the layout", () => {
    expect(keyOffset("KeyZ")).toBe(0); // W on AZERTY
    expect(keyOffset("KeyS")).toBe(1);
    expect(keyOffset("Slash")).toBe(16);
    expect(keyOffset("KeyQ")).toBe(12); // A on AZERTY
    expect(keyOffset("Digit0")).toBe(27);
    expect(keyOffset("KeyP")).toBe(28);
    expect(keyOffset("KeyK")).toBeNull();
    expect(keyOffset("Space")).toBeNull();
  });

  it("starts the keys on the segment's lowest C", () => {
    expect(baseFor([45, 72])).toBe(36);
    expect(baseFor(null)).toBe(48);
    expect(baseFor(undefined)).toBe(48);
    expect(pitchName(60)).toBe("C4");
  });

  it("plays a note per press and ends it on release", () => {
    const p = new VirtualPiano([60, 72]);
    expect(p.down("KeyZ")).toEqual([0x90, 60, 80]);
    expect(p.down("KeyZ")).toBeNull(); // held: no second note
    expect(p.down("KeyE")).toEqual([0x90, 76, 80]);
    // Shifting while a key is held still ends the note it started.
    expect(p.shift(1)).toBe(true);
    expect(p.up("KeyZ")).toEqual([0x80, 60, 0]);
    expect(p.up("KeyZ")).toBeNull();
    expect(p.down("KeyZ")).toEqual([0x90, 72, 80]);
    expect(p.releaseAll()).toEqual([
      [0x80, 76, 0],
      [0x80, 72, 0],
    ]);
  });

  it("stays on the MIDI range", () => {
    const p = new VirtualPiano([24, 30]);
    expect(p.shift(-1)).toBe(true);
    expect(p.shift(-1)).toBe(false);
    expect(p.range()).toBe("C0–E2");
    expect(new VirtualPiano([96, 99]).shift(1)).toBe(false);
  });

  it("draws black keys between white ones", () => {
    const d = diagram((c) => ({ Comma: ",", Period: ".", Semicolon: ";", Slash: "/" })[c] ?? c.replace(/^(Key|Digit)/, ""));
    expect(d[0]).toBe(" S D   G H J   L ;");
    expect(d[1]).toBe("Z X C V B N M , . /");
    expect(d[2]).toBe(" 2 3   5 6 7   9 0");
    expect(d[3]).toBe("Q W E R T Y U I O P");
  });
});

describe("piano at the bottom", async () => {
  const { keyBox, isBlack, LOWEST, HIGHEST } = await import("../src/pianoview");
  const { codesAt } = await import("../src/keys");

  it("lays 52 white keys edge to edge with black keys between", () => {
    const whites = [];
    for (let p = LOWEST; p <= HIGHEST; p++) if (!isBlack(p)) whites.push(keyBox(p));
    expect(whites.length).toBe(52);
    expect(whites[0].left).toBe(0);
    expect(whites[51].left + whites[51].width).toBeCloseTo(100);
    const cs = keyBox(61); // C#4 straddles C4 and D4
    const c = keyBox(60);
    expect(cs.left).toBeLessThan(c.left + c.width);
    expect(cs.left + cs.width).toBeGreaterThan(c.left + c.width);
  });

  it("names both letters where the rows overlap", () => {
    expect(codesAt(0)).toEqual(["KeyZ"]);
    expect(codesAt(12).sort()).toEqual(["Comma", "KeyQ"]);
    expect(codesAt(28)).toEqual(["KeyP"]);
    expect(codesAt(29)).toEqual([]);
  });
});
