// Finding a piece in the library: a search box, levels, a tag, "added
// only", and an order. The tags themselves come from the backend
// (practice::catalogue), curated or read from each score.

import type { LibraryPiece } from "./types";

export type SortKey = "level" | "title" | "composer" | "recent" | "tempo" | "bars";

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

/** Lower case without accents: "Bartók" → "bartok". */
export function fold(s: string): string {
  return s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

/** "folk-song" → "folk song". */
export function tagLabel(tag: string): string {
  return tag.replace(/-/g, " ");
}

/** The composer's surname: "Béla Bartók" → "Bartók", "Traditional (French)" → "Traditional". */
export function surname(composer: string): string {
  const words = composer.split(/\s+/).filter((w) => w && !w.startsWith("("));
  return words[words.length - 1] ?? composer;
}

export function matches(p: LibraryPiece, f: LibraryFilter): boolean {
  if (f.addedOnly && !p.added) return false;
  // Scores imported with the CLI have no level or tags: a level or tag
  // filter leaves them out.
  if (f.levels.length && (p.level === null || !f.levels.includes(p.level))) return false;
  if (f.tag && !p.tags.includes(f.tag)) return false;
  const words = fold(f.text).split(/\s+/).filter(Boolean);
  if (words.length) {
    const hay = fold([p.id ?? "", p.title, p.composer ?? "", p.collection ?? "", ...p.tags, ...p.tags.map(tagLabel)].join(" "));
    if (!words.every((w) => hay.includes(w))) return false;
  }
  return true;
}

/** The latest take of any of the piece's segments, or 0. */
function lastPractised(p: LibraryPiece): number {
  return Math.max(0, ...p.segments.map((s) => s.last_take ?? 0));
}

/** The pieces that match, in order. The library order breaks ties, and
 * imported scores stay after the repertoire. */
export function arrange(pieces: LibraryPiece[], f: LibraryFilter): LibraryPiece[] {
  const order = new Map(pieces.map((p, i) => [p, i]));
  const imported = (p: LibraryPiece) => (p.id === null ? 1 : 0);
  const key = (p: LibraryPiece): (number | string)[] => {
    switch (f.sort) {
      case "level":
        return [imported(p), p.level ?? 99];
      case "recent":
        return [-lastPractised(p), imported(p), p.level ?? 99];
      case "title":
        return [imported(p), fold(p.title)];
      case "composer":
        return [imported(p), fold(surname(p.composer ?? ""))];
      case "tempo":
        return [imported(p), p.tempo ?? Infinity];
      case "bars":
        return [imported(p), p.bars ?? Infinity];
    }
  };
  const cmp = (a: (number | string)[], b: (number | string)[]) => {
    for (let i = 0; i < a.length; i++) {
      if (a[i] < b[i]) return -1;
      if (a[i] > b[i]) return 1;
    }
    return 0;
  };
  return pieces
    .filter((p) => matches(p, f))
    .sort((a, b) => cmp(key(a), key(b)) || order.get(a)! - order.get(b)!);
}

/** Every tag in the library, with how many pieces carry it, most common first. */
export function tagCounts(pieces: LibraryPiece[]): { tag: string; count: number }[] {
  const counts = new Map<string, number>();
  for (const p of pieces) for (const t of p.tags) counts.set(t, (counts.get(t) ?? 0) + 1);
  return [...counts].map(([tag, count]) => ({ tag, count })).sort((a, b) => b.count - a.count || a.tag.localeCompare(b.tag));
}

/** The levels present, lowest first. */
export function levelsOf(pieces: LibraryPiece[]): number[] {
  return [...new Set(pieces.map((p) => p.level).filter((l): l is number => l !== null))].sort((a, b) => a - b);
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
