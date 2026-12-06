// A stand-in for the Rust side in a plain browser (`npm run dev`), built
// from real segment views and saved takes (test/fixtures.json, written by
// `cargo test -p practice --test ui_fixtures -- --ignored`).
//
// Record plays the count-in at the segment's tempo, "receives" a few notes
// while it goes through the bars, and at the end saves the next fixture take
// recorded on that segment.

import fixtures from "./fixtures.json";
import { fixtureViews } from "./fixtureviews";
import type { Backend, TakeHandlers } from "../src/api";
import type { Library, PieceView, Review, Saved, TakeResult, TakeSummary } from "../src/types";

interface FixtureTake {
  segment: number;
  saved: Saved;
  result: TakeResult;
}

export function mockBackend(): Backend {
  const segments = fixtureViews();
  const pool = fixtures.takes as unknown as FixtureTake[];
  const recorded: FixtureTake[] = [];
  // The latest review of each take, as the store keeps its latest snapshot.
  const reviews = new Map<number, Review>();
  let handlers: TakeHandlers | null = null;
  let stop: (() => void) | null = null;
  const bundled = "The Reaper's Song, Album for the Young op. 68 no. 18";
  const added = new Set<string>([bundled]);

  const summary = (t: FixtureTake): TakeSummary => ({ ...t.result.take, labelled: reviews.has(t.saved.take_id) });

  return {
    async library(): Promise<Library> {
      const titles = [...new Set(segments.map((s) => s.title))];
      return {
        db_path: "(browser preview: nothing is saved)",
        pieces: [
          ...titles.map((title) => ({
            id: title === bundled ? "schumann-op68-18" : null,
            title,
            composer: title === bundled ? "Robert Schumann" : null,
            level: title === bundled ? 3 : null,
            licence: null,
            collection: title === bundled ? "Album for the Young op. 68" : null,
            tags: title === bundled ? ["character-piece", "chords", "staccato", "repeats"] : [],
            bars: title === bundled ? 36 : null,
            time: title === bundled ? "6/8" : null,
            tempo: title === bundled ? 100 : null,
            added: added.has(title) || title !== bundled,
            segments: segments
              .filter((s) => s.title === title)
              .map((s) => {
                const mine = recorded.filter((t) => t.segment === s.segment_id);
                return {
                  id: s.segment_id,
                  name: s.name,
                  spec: s.spec,
                  target_bpm: s.target_bpm,
                  hands: s.hands,
                  tempo_percent: s.tempo_percent,
                  unfolded_start: s.unfolded_start,
                  unfolded_end: s.unfolded_end,
                  takes: mine.length,
                  last_take: mine.length ? mine[mine.length - 1].saved.take_id : null,
                  last: mine.length ? mine[mine.length - 1].result.take.grade : null,
                };
              }),
          })),
          {
            id: "schumann-op68-1",
            title: "Melody, Album for the Young op. 68 no. 1",
            composer: "Robert Schumann",
            level: 2,
            licence: null,
            collection: "Album for the Young op. 68",
            tags: ["character-piece", "chords", "repeats"],
            bars: 20,
            time: "4/4",
            tempo: 84,
            added: added.has("schumann-op68-1"),
            segments: [],
          },
          {
            id: "bartok-for-children-1",
            title: "Süssünk, süssünk valamit, For Children book 1 no. 1",
            composer: "Béla Bartók",
            level: 2,
            licence: null,
            collection: "For Children, book 1",
            tags: ["folk-song", "staccato"],
            bars: 24,
            time: "2/4",
            tempo: 112,
            added: added.has("bartok-for-children-1"),
            segments: [],
          },
        ],
      };
    },
    async addPiece(id) {
      // The fixtures have no segments for the other pieces: they show as
      // added, with none.
      added.add(id);
    },
    async previewPiece(id) {
      const p = (fixtures.previews as unknown as Record<string, PieceView>)[id];
      if (!p) throw new Error(`no piece ${JSON.stringify(id)} in the repertoire`);
      return p;
    },
    async segment(id) {
      const s = segments.find((x) => x.segment_id === id);
      if (!s) throw new Error(`no segment ${id}`);
      return s;
    },
    async ports() {
      return { inputs: ["Digital Piano MIDI 1"], outputs: ["Digital Piano MIDI 1", "Midi Through Port-0"] };
    },
    async startTake(req) {
      // Kept for the end-to-end test.
      (window as unknown as { lastTake?: unknown }).lastTake = req;
      const s = await this.segment(req.segment);
      const take = pool.find((t) => t.segment === req.segment && !recorded.includes(t));
      const beat = (s.cue.beat * s.target_bpm) / (req.tempo ?? s.target_bpm) * 1000;
      const timers: number[] = [];
      const at = (ms: number, f: () => void) => timers.push(window.setTimeout(f, ms));
      const h = handlers!;
      let finished = false;
      const finish = () => {
        if (finished) return;
        finished = true;
        timers.forEach(clearTimeout);
        if (!take) {
          h.error("The browser preview has no more recorded takes for this segment.");
          return;
        }
        recorded.push(take);
        h.saved({ ...take.saved, cold_review: req.cold && take.saved.cold_review, cold_note: req.cold ? take.saved.cold_note : null });
      };
      stop = finish;
      at(50, () => h.event({ event: "opened", input: "Digital Piano MIDI 1" }));
      at(60, () => h.event({ event: "click_output", output: "Digital Piano MIDI 1" }));
      const n = req.count_in === 0 ? 0 : s.cue.count_in_clicks;
      for (let i = 0; i < n; i++) {
        at(400 + i * beat, () => h.event({ event: "count", n: (i % s.cue.beats_per_bar) + 1, i, of: n }));
      }
      const play = 400 + n * beat;
      at(play, () => h.event({ event: n ? "play" : "ready" }));
      // The bars at the take's tempo, then the end one beat after the last.
      const scale = (s.target_bpm / (req.tempo ?? s.target_bpm)) * 1000;
      s.cue.bars.forEach((b, index) => at(play + b.start * scale, () => h.event({ event: "bar", index, measure: b.measure, pass: b.pass })));
      const end = play + s.cue.length * scale + beat;
      for (let k = 1; k <= 12; k++) at(play + ((k - 1) / 12) * s.cue.length * scale, () => h.event({ event: "note", count: k }));
      at(end, () => h.event({ event: "end" }));
      at(end, finish);
    },
    async stopTake() {
      stop?.();
    },
    async playKey(bytes) {
      // The preview saves its recorded takes; the keys are only logged, for
      // the end-to-end test.
      ((window as unknown as { playedKeys?: number[][] }).playedKeys ??= []).push(bytes);
    },
    async takes(segment) {
      return recorded.filter((t) => t.segment === segment).map(summary).reverse();
    },
    async takeResult(takeId) {
      const t = recorded.find((x) => x.saved.take_id === takeId);
      if (!t) throw new Error(`no take ${takeId}`);
      return { ...t.result, take: summary(t), label: null, review: reviews.get(takeId) ?? null };
    },
    async reviewTake(takeId, rating, disputed, missed) {
      // The e2e test slows saves down, or fails the next one.
      const knobs = (globalThis as { mockReviews?: { delayMs: number; failNext: boolean; calls: number[][] } }).mockReviews;
      if (knobs) {
        knobs.calls.push([...disputed]);
        await new Promise((r) => setTimeout(r, knobs.delayMs));
        if (knobs.failNext) {
          knobs.failNext = false;
          throw new Error("the review could not be saved (test)");
        }
      }
      const t = recorded.find((x) => x.saved.take_id === takeId);
      if (!t) throw new Error(`no take ${takeId}`);
      const o = t.result.evaluation.outcome;
      if (o.status !== "graded") throw new Error(`take ${takeId} is ungraded, so there is nothing to review`);
      if (disputed.some((i) => i >= t.result.evaluation.findings.length)) throw new Error("no such finding");
      // The first review of every fourth reviewed take holds it out.
      const held = reviews.get(takeId)?.held_out ?? reviews.size % 4 === 3;
      const r: Review = {
        rating: rating ?? o.rating,
        corrected: (rating !== null && rating !== o.rating) || disputed.length > 0 || missed.length > 0,
        disputed: [...disputed],
        missed: [...missed],
        held_out: held,
      };
      reviews.set(takeId, r);
      return r;
    },
    async onTake(h) {
      handlers = h;
    },
  };
}
