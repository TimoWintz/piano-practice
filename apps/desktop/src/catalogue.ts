// Finding a piece in the library: a search box, levels, a tag, "added
// only", and an order. What matches, and in what order, is worked out by
// the backend (practice::catalogue::Query), the same way for the CLI; the
// window keeps the choice between runs and turns it into a query.

import type { Query, Sort } from "./types";

export type SortKey = Exclude<Sort, "library">;

export const SORTS: { key: SortKey; label: string }[] = [
  { key: "level", label: "Level" },
  { key: "recent", label: "Recently practised" },
  { key: "title", label: "Title" },
  { key: "composer", label: "Composer" },
  { key: "tempo", label: "Slowest first" },
  { key: "bars", label: "Shortest first" },
];

export interface LibraryFilter {
  text: string;
  /** Empty: every level. */
  levels: number[];
  tag: string | null;
  addedOnly: boolean;
  sort: SortKey;
}

export const NO_FILTER: LibraryFilter = { text: "", levels: [], tag: null, addedOnly: false, sort: "level" };

/** Whether anything narrows the list (the order does not). */
export function isFiltered(f: LibraryFilter): boolean {
  return f.text.trim() !== "" || f.levels.length > 0 || f.tag !== null || f.addedOnly;
}

/** What to ask the backend for. */
export function toQuery(f: LibraryFilter): Query {
  return {
    levels: f.levels,
    tags: f.tag ? [f.tag] : [],
    text: f.text.trim() ? f.text : null,
    added: f.addedOnly ? true : null,
    sort: f.sort,
  };
}

/** "folk-song" → "folk song". */
export function tagLabel(tag: string): string {
  return tag.replace(/-/g, " ");
}

/** A saved filter, made safe against an older or hand-edited one. */
export function loadFilter(raw: string | null): LibraryFilter {
  try {
    const v = JSON.parse(raw ?? "{}");
    return {
      text: typeof v.text === "string" ? v.text : "",
      levels: Array.isArray(v.levels) ? v.levels.filter((l: unknown) => typeof l === "number") : [],
      tag: typeof v.tag === "string" ? v.tag : null,
      addedOnly: v.addedOnly === true,
      sort: SORTS.some((s) => s.key === v.sort) ? v.sort : "level",
    };
  } catch {
    return { ...NO_FILTER };
  }
}
