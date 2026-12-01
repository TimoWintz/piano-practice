// The segment views in test/fixtures.json, with the parts every view of a
// score shares (MusicXML, note table, bars) put back: the fixture writer
// (crates/practice/tests/ui_fixtures.rs) keeps them once per title.

import fixtures from "./fixtures.json";
import type { SegmentView } from "../src/types";

export function fixtureViews(): SegmentView[] {
  const scores = fixtures.scores as unknown as Record<string, Pick<SegmentView, "xml" | "notes" | "score_bars" | "unfolded">>;
  return (fixtures.segments as unknown as Omit<SegmentView, "xml" | "notes" | "score_bars" | "unfolded">[]).map(
    (s) => ({ ...scores[s.title], ...s }) as SegmentView,
  );
}
