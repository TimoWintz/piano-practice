import { describe, expect, it } from "vitest";
import { NO_FILTER, isFiltered, loadFilter, toQuery } from "../src/catalogue";

// What matches and in what order is tested with the backend
// (practice::app and practice::catalogue).
describe("the library's filter", () => {
  it("says whether anything narrows the list", () => {
    expect(isFiltered(NO_FILTER)).toBe(false);
    expect(isFiltered({ ...NO_FILTER, sort: "title" })).toBe(false);
    expect(isFiltered({ ...NO_FILTER, text: " x " })).toBe(true);
  });

  it("asks the backend for what it shows", () => {
    expect(toQuery(NO_FILTER)).toEqual({ levels: [], tags: [], text: null, added: null, sort: "level" });
    expect(toQuery({ text: "petzold", levels: [2], tag: "classical", addedOnly: true, sort: "recent" })).toEqual({
      levels: [2],
      tags: ["classical"],
      text: "petzold",
      added: true,
      sort: "recent",
    });
  });

  it("reads a saved filter defensively", () => {
    expect(loadFilter(null)).toEqual(NO_FILTER);
    expect(loadFilter("not json")).toEqual(NO_FILTER);
    expect(loadFilter('{"sort":"nonsense","levels":[2,"x"],"tag":"canon","addedOnly":1}')).toEqual({ ...NO_FILTER, levels: [2], tag: "canon" });
  });
});
