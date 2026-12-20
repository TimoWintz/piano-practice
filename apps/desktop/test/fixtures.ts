// test/fixtures.json, typed: real segment views, saved takes, piece
// previews and a library, written by crates/practice/tests/ui_fixtures.rs
// with the same code the app calls. That test fails when the file is out
// of date, and the TypeScript types are generated from the same Rust types
// (crates/schedule/tests/bindings.rs), so the two cannot drift apart
// unnoticed.
//
// The parts every view of a score shares (MusicXML, note table, bars) are
// written once per title, and put back here.

import raw from "./fixtures.json";
import type { Library, PieceView, Saved, SegmentView, TakeResult } from "../src/types";

/** What the views of one score share. */
type Shared = Pick<SegmentView, "xml" | "notes" | "score_bars" | "unfolded">;

/** A saved take, as the window gets it. */
export interface FixtureTake {
  segment: number;
  saved: Saved;
  result: TakeResult;
}

interface FixtureFile {
  scores: Record<string, Shared>;
  segments: Omit<SegmentView, keyof Shared>[];
  takes: FixtureTake[];
  previews: Record<string, Omit<PieceView, "xml" | "notes" | "score_bars">>;
  library: Library;
}

/** A type as TypeScript reads it from a JSON file: one of a few strings
 * is a string, and a tuple an array. */
type Json<T> = T extends string
  ? string
  : T extends number | boolean | null
    ? T
    : T extends readonly (infer E)[]
      ? Json<E>[]
      : { [K in keyof T]: Json<T[K]> };

// The file is checked against the Rust types, widened as above: a field
// missing, renamed or of another kind is a type error here. The widening
// is all the cast takes back.
const file = (raw satisfies Json<FixtureFile>) as unknown as FixtureFile;

const shared = (title: string): Shared => {
  const s = file.scores[title];
  if (!s) throw new Error(`test/fixtures.json has no score called ${JSON.stringify(title)}`);
  return s;
};

export const fixtures = {
  /** Every segment view, whole. */
  segments: (): SegmentView[] => file.segments.map((s) => ({ ...shared(s.title), ...s })),
  takes: file.takes,
  /** Each previewed piece by repertoire id, whole. */
  previews: (): Record<string, PieceView> =>
    Object.fromEntries(Object.entries(file.previews).map(([id, p]) => {
      const { xml, notes, score_bars } = shared(p.title);
      return [id, { ...p, xml, notes, score_bars }];
    })),
  library: file.library,
};
