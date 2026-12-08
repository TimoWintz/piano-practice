import { describe, expect, it } from "vitest";
import { NO_FILTER, arrange, fold, isFiltered, levelsOf, loadFilter, surname, tagCounts, type LibraryFilter } from "../src/catalogue";
import type { LibraryPiece, SegmentSummary } from "../src/types";

const piece = (id: string | null, title: string, extra: Partial<LibraryPiece> = {}): LibraryPiece => ({
  id,
  title,
  composer: null,
  level: null,
  licence: null,
  collection: null,
  tags: [],
  bars: null,
  time: null,
  tempo: null,
  added: id === null,
  segments: [],
  ...extra,
});

const seg = (last_take: number | null): SegmentSummary => ({
  id: 1, item_type: "segment", parent_id: null, name: "", spec: "1-4", target_bpm: 60, hands: "both", tempo_percent: 100,
  unfolded_start: 0, unfolded_end: 3, takes: last_take ? 1 : 0, last_take, last: null,
});

const lib: LibraryPiece[] = [
  piece("hot-cross-buns", "Hot Cross Buns", { composer: "Traditional (English)", level: 1, tags: ["folk-song", "five-finger"], bars: 8, tempo: 80 }),
  piece("schumann-op68-10", "The Happy Farmer, Album for the Young op. 68 no. 10", {
    composer: "Robert Schumann",
    collection: "Album for the Young op. 68",
    level: 3,
    tags: ["character-piece", "left-hand-melody", "chords"],
    bars: 21,
    tempo: 84,
    added: true,
    segments: [seg(7)],
  }),
  piece("bartok-for-children-3", "Elvesztettem páromat, For Children book 1 no. 3", {
    composer: "Béla Bartók",
    collection: "For Children, book 1",
    level: 2,
    tags: ["folk-song", "chords"],
    bars: 25,
    tempo: 72,
    added: true,
    segments: [seg(12)],
  }),
  piece("ode-to-joy", "Ode to Joy", { composer: "Ludwig van Beethoven", level: 1, tags: ["classical-theme", "five-finger"], bars: 16, tempo: 84 }),
  piece(null, "My own score", { segments: [seg(3)] }),
];

const ids = (f: Partial<LibraryFilter>) => arrange(lib, { ...NO_FILTER, ...f }).map((p) => p.id);

describe("finding a piece", () => {
  it("sorts by level by default, keeping the library order within a level and imported scores last", () => {
    expect(ids({})).toEqual(["hot-cross-buns", "ode-to-joy", "bartok-for-children-3", "schumann-op68-10", null]);
  });

  it("sorts by title, composer surname, tempo, length and last practice", () => {
    expect(ids({ sort: "title" })).toEqual(["bartok-for-children-3", "hot-cross-buns", "ode-to-joy", "schumann-op68-10", null]);
    expect(ids({ sort: "composer" })).toEqual(["bartok-for-children-3", "ode-to-joy", "schumann-op68-10", "hot-cross-buns", null]);
    expect(ids({ sort: "tempo" })[0]).toBe("bartok-for-children-3");
    expect(ids({ sort: "bars" })[0]).toBe("hot-cross-buns");
    // Latest take first; never practised after, by level.
    expect(ids({ sort: "recent" })).toEqual(["bartok-for-children-3", "schumann-op68-10", null, "hot-cross-buns", "ode-to-joy"]);
  });

  it("searches title, composer, collection and tags, ignoring case and accents", () => {
    expect(ids({ text: "BARTOK" })).toEqual(["bartok-for-children-3"]);
    expect(ids({ text: "album farmer" })).toEqual(["schumann-op68-10"]);
    expect(ids({ text: "left hand" })).toEqual(["schumann-op68-10"]);
    expect(ids({ text: "left-hand-melody" })).toEqual(["schumann-op68-10"]);
    expect(ids({ text: "own" })).toEqual([null]);
  });

  it("filters by levels, a tag and what is added; imported scores have neither level nor tags", () => {
    expect(ids({ levels: [1, 3] })).toEqual(["hot-cross-buns", "ode-to-joy", "schumann-op68-10"]);
    expect(ids({ tag: "folk-song" })).toEqual(["hot-cross-buns", "bartok-for-children-3"]);
    expect(ids({ addedOnly: true })).toEqual(["bartok-for-children-3", "schumann-op68-10", null]);
    expect(ids({ tag: "chords", levels: [2] })).toEqual(["bartok-for-children-3"]);
    expect(isFiltered(NO_FILTER)).toBe(false);
    expect(isFiltered({ ...NO_FILTER, sort: "title" })).toBe(false);
    expect(isFiltered({ ...NO_FILTER, text: " x " })).toBe(true);
  });

  it("counts tags and levels", () => {
    expect(tagCounts(lib).slice(0, 3)).toEqual([
      { tag: "chords", count: 2 },
      { tag: "five-finger", count: 2 },
      { tag: "folk-song", count: 2 },
    ]);
    expect(levelsOf(lib)).toEqual([1, 2, 3]);
  });

  it("reads a saved filter defensively", () => {
    expect(loadFilter(null)).toEqual(NO_FILTER);
    expect(loadFilter("not json")).toEqual(NO_FILTER);
    expect(loadFilter('{"sort":"nonsense","levels":[2,"x"],"tag":"canon","addedOnly":1}')).toEqual({ ...NO_FILTER, levels: [2], tag: "canon" });
  });

  it("folds names", () => {
    expect(fold("Dvořák, Frère, Süss")).toBe("dvorak, frere, suss");
    expect(surname("Béla Bartók")).toBe("Bartók");
    expect(surname("Traditional (French)")).toBe("Traditional");
  });
});
