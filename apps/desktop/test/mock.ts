// A stand-in for the Rust side in a plain browser (`npm run dev`), built
// from real segment views and saved takes (test/fixtures.json, written by
// `cargo test -p practice --test ui_fixtures -- --ignored`).
//
// Record plays the count-in at the segment's tempo, "receives" a few notes
// while it goes through the bars, and at the end saves the next fixture take
// recorded on that segment. In wait mode it waits for the keys played on
// the window's piano instead, onset by onset, as the Rust side does.

import fixtures from "./fixtures.json";
import { fixtureViews } from "./fixtureviews";
import type { Backend, TakeHandlers } from "../src/api";
import { type AutoContext, type AutoDay, MockSession, mockHome, newDay } from "./mockauto";
import type { ItemChange, Library, LibraryPiece, PieceView, Profiles, Query, Review, Saved, SegmentSummary, SegmentView, TakeResult, TakeSummary } from "../src/types";

interface FixtureTake {
  segment: number;
  saved: Saved;
  result: TakeResult;
}

export function mockBackend(): Backend {
  const segments = fixtureViews();
  const pool = fixtures.takes as unknown as FixtureTake[];
  let handlers: TakeHandlers | null = null;
  let stop: (() => void) | null = null;
  /** A wait-mode take: what a key played does. */
  let waitKey: ((pitch: number) => void) | null = null;
  // Each profile is a log of its own: what it added, its takes and their
  // reviews. The first has the fixtures' pieces; a new one has nothing.
  interface MockProfile {
    id: string;
    name: string;
    added: Set<string>;
    recorded: FixtureTake[];
    /** The latest review of each take, as the store keeps its latest snapshot. */
    reviews: Map<number, Review>;
    /** Has the scores the fixtures' other segments come from (imported with the CLI). */
    imported: boolean;
    /** Segments put away, and target tempos set, by id. */
    archived: Set<number>;
    tempos: Map<number, number>;
    /** Practice status of each piece set, by library piece id. */
    statuses: Map<number, LibraryPiece["status"]>;
    /** Auto schedule: today's skips and what was played, and the session under way. */
    day: AutoDay;
    session: MockSession | null;
  }
  const fresh = () => ({
    archived: new Set<number>(),
    tempos: new Map<number, number>(),
    statuses: new Map<number, LibraryPiece["status"]>(),
    day: newDay(),
    session: null as MockSession | null,
  });
  const profiles: MockProfile[] = [{ id: "default", name: "Default", added: new Set(["schumann-op68-18"]), recorded: [], reviews: new Map(), imported: true, ...fresh() }];
  // The e2e test can start with more players: their names, before the page loads.
  for (const name of (globalThis as { mockProfiles?: string[] }).mockProfiles ?? []) {
    const id = name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "profile";
    profiles.push({ id, name, added: new Set(), recorded: [], reviews: new Map(), imported: false, ...fresh() });
  }
  let open = profiles[0];
  const listing = (): Profiles => ({
    current: open.id,
    profiles: [profiles[0], ...profiles.slice(1).sort((a, b) => a.name.localeCompare(b.name))].map(({ id, name }) => ({ id, name })),
  });
  const checkName = (name: string, except?: string): string => {
    const n = name.trim().replace(/\s+/g, " ");
    if (!n) throw new Error("a profile needs a name");
    if ([...n].length > 40) throw new Error("a profile's name can have at most 40 characters");
    const taken = profiles.find((p) => p.id !== except && p.name.toLowerCase() === n.toLowerCase());
    if (taken) throw new Error(`there is already a profile called "${taken.name}"`);
    return n;
  };
  const busy = () => {
    if (stop) throw new Error("Stop the take before changing profile.");
  };

  /** The fixtures' library as the open profile has it: what it added, and
   * the takes recorded here on each segment and variant. */
  const base = fixtures.library as unknown as Library;
  /** Every segment and variant of the fixtures, archived or not. */
  const allSegments = base.pieces.flatMap((p) => p.groups.flatMap((g) => g.variants));
  /** Archived itself, or with its segment. */
  const isArchived = (v: SegmentSummary) => open.archived.has(v.id) || (v.parent_id !== null && open.archived.has(v.parent_id));
  /** Its target tempo: a variant's follows its segment's, as in the store. */
  const targetOf = (v: SegmentSummary) => {
    const tempo = open.tempos.get(v.parent_id ?? v.id);
    if (tempo === undefined) return v.target_bpm;
    return v.parent_id === null ? tempo : Math.max(1, Math.round((tempo * v.tempo_percent) / 100));
  };
  /** A piece's id in the library once added: the fixtures' own, or one made
   * up for a piece added in the preview. */
  const pieceIdOf = (p: LibraryPiece, index: number, added: boolean) => p.piece_id ?? (added ? 1000 + index : null);

  const library = async (): Promise<Library> => {
    const pieces: LibraryPiece[] = base.pieces
      .map((p, index) => ({ p, index }))
      .filter(({ p }) => p.id !== null || open.imported)
      .map(({ p, index }) => {
        const added = p.id === null || open.added.has(p.id);
        const groups = (added ? p.groups : [])
          .filter((g) => !open.archived.has(g.id))
          .map((g) => {
            const variants = g.variants
              .filter((v) => !isArchived(v))
              .map((v) => {
                const mine = open.recorded.filter((t) => t.segment === v.id);
                const last = mine[mine.length - 1];
                return { ...v, target_bpm: targetOf(v), takes: mine.length, last_take: last?.saved.take_id ?? null, last: last?.result.take.grade ?? null };
              });
            return { ...g, variants, ...progress(variants) };
          });
        const piece_id = pieceIdOf(p, index, added);
        const status = (piece_id !== null && open.statuses.get(piece_id)) || p.status;
        // Archived segments are listed apart, to be restored.
        const archived = (added ? p.groups : []).filter((g) => open.archived.has(g.id)).map((g) => g.variants.find((v) => v.id === g.id) ?? g.variants[0]);
        return { ...p, added, piece_id, status, groups, archived, ...progress(groups.flatMap((g) => g.variants)) };
      });
    const tags = new Map<string, number>();
    for (const t of pieces.flatMap((p) => p.tags)) tags.set(t, (tags.get(t) ?? 0) + 1);
    return {
      version: 0,
      db_path: "(browser preview: nothing is saved)",
      profile: open.name,
      pieces,
      tags: [...tags].map(([tag, count]) => ({ tag, count })).sort((a, b) => b.count - a.count || (a.tag < b.tag ? -1 : 1)),
      levels: [...new Set(pieces.flatMap((p) => (p.level === null ? [] : [p.level])))].sort((a, b) => a - b),
    };
  };

  let sent: Library | null = null;
  let versions = 0;

  /** A segment's settings before and after `apply`, as the backend tells them. */
  const segmentOf = (id: number) => {
    const seg = allSegments.find((v) => v.id === id);
    if (!seg) throw new Error(`no segment with id ${id}`);
    return seg;
  };
  const change = (id: number, field: string, apply: () => void): ItemChange => {
    const seg = segmentOf(id);
    const look = () => ({ name: seg.name, target_bpm: targetOf(seg), archived: isArchived(seg) });
    const before = look();
    apply();
    const after = look();
    return {
      id,
      field,
      before_name: before.name,
      name: after.name,
      before_target_bpm: before.target_bpm,
      target_bpm: after.target_bpm,
      was_archived: before.archived,
      archived: after.archived,
      variants: allSegments.filter((v) => v.parent_id === id).length,
    };
  };

  const summary = (t: FixtureTake): TakeSummary => ({ ...t.result.take, labelled: open.reviews.has(t.saved.take_id) });

  /** Ids of takes made up, after the fixtures'. */
  let madeUpIds = 1000;
  const madeUp = (segment: number, wait: boolean): FixtureTake => {
    const graded = pool.filter((t) => t.result.evaluation.outcome.status === "graded");
    const from = wait ? pool.find((t) => t.result.evaluation.outcome.status !== "graded")! : graded[madeUpIds % graded.length];
    const id = ++madeUpIds;
    const copy = JSON.parse(JSON.stringify(from)) as FixtureTake;
    copy.segment = segment;
    copy.saved.take_id = id;
    copy.result.take.id = id;
    copy.result.take.segment_id = segment;
    copy.result.headline = copy.result.headline.replace(/^Take \d+/, `Take ${id}`);
    return copy;
  };

  const auto: AutoContext = {
    library,
    take(id) {
      const t = open.recorded.find((x) => x.saved.take_id === id);
      return t && { segment: t.segment, grade: t.result.take.grade };
    },
    setTargetTempo: (id, bpm) => backend.setTargetTempo(id, bpm),
    archiveSegment: (id) => backend.archiveSegment(id),
    minutes: () => ({ week: 42 + open.recorded.length * 0.5, today: open.recorded.length * 0.5 }),
  };

  const backend: Backend = {
    async library(): Promise<Library> {
      // As the backend: each library sent has a version of its own, and
      // a search arranges the one sent last.
      sent = { ...(await library()), version: ++versions };
      return sent;
    },
    async arrangeLibrary(q) {
      sent ??= { ...(await library()), version: ++versions };
      return { version: sent.version, order: arrange(sent, q) };
    },
    async addPiece(id) {
      // The fixtures have no segments for the other pieces: they show as
      // added, with none.
      open.added.add(id);
    },
    async archiveSegment(id) {
      return change(id, "archived", () => open.archived.add(id));
    },
    async restoreSegment(id) {
      const seg = segmentOf(id);
      if (seg.parent_id !== null && open.archived.has(seg.parent_id)) {
        throw new Error(`item ${id} is a variant of archived segment ${seg.parent_id}: restore that segment first`);
      }
      return change(id, "archived", () => open.archived.delete(id));
    },
    async setTargetTempo(id, bpm) {
      // As practice::pipeline::valid_tempo and store::Store::set_item.
      if (!(Number.isFinite(bpm) && bpm > 0)) throw new Error(`tempo must be a positive number of quarter notes per minute, not ${bpm}`);
      const seg = segmentOf(id);
      if (seg.parent_id !== null) throw new Error(`item ${id} is a variant of ${seg.parent_id}: its name and tempo follow that segment's`);
      return change(id, "target_bpm", () => open.tempos.set(id, bpm));
    },
    async setPieceStatus(pieceId, status) {
      const p = (await library()).pieces.find((x) => x.piece_id === pieceId && x.added);
      if (!p) throw new Error(`no piece with id ${pieceId} in the library`);
      open.statuses.set(pieceId, status);
      return { piece_id: pieceId, before: p.status, status };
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
      // The fixtures' takes first; after them, in an Auto-schedule
      // session, one made up from a fixture take (an ungraded one for wait
      // mode), so the session can go on.
      const take = pool.find((t) => t.segment === req.segment && !open.recorded.includes(t)) ?? (open.session ? madeUp(req.segment, req.wait) : undefined);
      const beat = (s.cue.beat * s.target_bpm) / (req.tempo ?? s.target_bpm) * 1000;
      const timers: number[] = [];
      const at = (ms: number, f: () => void) => timers.push(window.setTimeout(f, ms));
      const h = handlers!;
      let finished = false;
      const finish = () => {
        if (finished) return;
        finished = true;
        stop = null;
        waitKey = null;
        timers.forEach(clearTimeout);
        if (!take) {
          h.error("The browser preview has no more recorded takes for this segment.");
          return;
        }
        open.recorded.push(take);
        h.saved({ ...take.saved, cold_review: req.cold && take.saved.cold_review, cold_note: req.cold ? take.saved.cold_note : null });
      };
      stop = finish;
      if (req.wait) {
        waitKey = waitTake(s, h, () => {
          h.event({ event: "end" });
          finish();
        });
        return;
      }
      at(50, () => h.event({ event: "opened", input: "Digital Piano MIDI 1" }));
      at(60, () => h.event({ event: "click_output", output: "Digital Piano MIDI 1" }));
      const n = req.count_in === 0 ? 0 : s.cue.count_in_clicks;
      for (let i = 0; i < n; i++) {
        at(400 + i * beat, () => h.event({ event: "count", n: (i % s.cue.beats_per_bar) + 1, i, of: n }));
      }
      const lead = n ? (s.cue.lead_in ?? n * s.cue.beat) * (beat / s.cue.beat) : 0;
      const play = 400 + lead;
      at(play, () => h.event(n ? { event: "play", beat: null } : { event: "ready" }));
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
      if (bytes[0] >> 4 === 9 && bytes[2] > 0) waitKey?.(bytes[1]);
    },
    async takes(segment) {
      return open.recorded.filter((t) => t.segment === segment).map(summary).reverse();
    },
    async takeResult(takeId) {
      const t = open.recorded.find((x) => x.saved.take_id === takeId);
      if (!t) throw new Error(`no take ${takeId}`);
      return { ...t.result, take: summary(t), label: null, review: open.reviews.get(takeId) ?? null };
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
      const t = open.recorded.find((x) => x.saved.take_id === takeId);
      if (!t) throw new Error(`no take ${takeId}`);
      const o = t.result.evaluation.outcome;
      if (o.status !== "graded") throw new Error(`take ${takeId} is ungraded, so there is nothing to review`);
      if (disputed.some((i) => i >= t.result.evaluation.findings.length)) throw new Error("no such finding");
      // The first review of every fourth reviewed take holds it out.
      const held = open.reviews.get(takeId)?.held_out ?? open.reviews.size % 4 === 3;
      const r: Review = {
        rating: rating ?? o.rating,
        corrected: (rating !== null && rating !== o.rating) || disputed.length > 0 || missed.length > 0,
        disputed: [...disputed],
        missed: [...missed],
        held_out: held,
      };
      open.reviews.set(takeId, r);
      return r;
    },
    async reportTake(takeId, comment) {
      if (!open.recorded.some((x) => x.saved.take_id === takeId)) throw new Error(`no take ${takeId}`);
      // The e2e test reads what the window sent.
      ((globalThis as { mockReports?: { takeId: number; comment: string }[] }).mockReports ??= []).push({ takeId, comment });
      const dir = "/home/player/.local/share/piano-practice/reports";
      return { dir, path: `${dir}/take-${takeId}-${open.id}-20261210-101500.txt` };
    },
    async openReports() {},
    async profiles() {
      return listing();
    },
    async switchProfile(id) {
      busy();
      const p = profiles.find((x) => x.id === id);
      if (!p) throw new Error(`no profile "${id}"`);
      open = p;
      sent = null;
      return listing();
    },
    async createProfile(name) {
      busy();
      const n = checkName(name);
      const stem = n.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "profile";
      let id = stem;
      for (let i = 2; id === "default" || profiles.some((p) => p.id === id); i++) id = `${stem}-${i}`;
      open = { id, name: n, added: new Set(), recorded: [], reviews: new Map(), imported: false, ...fresh() };
      profiles.push(open);
      sent = null;
      return listing();
    },
    async renameProfile(id, name) {
      const p = profiles.find((x) => x.id === id);
      if (!p) throw new Error(`no profile "${id}"`);
      p.name = checkName(name, id);
      return listing();
    },
    async onTake(h) {
      handlers = h;
    },
    async autoHome() {
      return mockHome(auto, open.day);
    },
    async sessionStart(minutes) {
      if (!(minutes > 0 && minutes <= 240)) throw new Error(`a session lasts between a minute and four hours, not ${minutes} minutes`);
      open.session = new MockSession(auto, open.day, minutes);
      return open.session.show();
    },
    async sessionView() {
      return open.session ? open.session.show() : null;
    },
    async sessionAct(action) {
      if (!open.session) throw new Error("No Auto-schedule session is under way.");
      // Kept for the end-to-end test.
      ((globalThis as { sessionActions?: unknown[] }).sessionActions ??= []).push(action);
      return open.session.act(action);
    },
    async sessionFinish() {
      open.session = null;
    },
  };
  return backend;
}

/** The onsets of a segment in playing order, from its note table: each
 * bar visit's notes for the hands it asks for, struck (not tied over), by
 * onset. */
export function waitOnsets(s: SegmentView): { bar: number; notes: number[]; pitches: number[] }[] {
  const out: { bar: number; notes: number[]; pitches: number[] }[] = [];
  s.cue.bars.forEach((b, bar) => {
    const notes = s.notes
      .filter((n) => n.measure === b.measure && !n.tied && !n.accompaniment && (s.hands === "both" || n.hand === s.hands))
      .sort((x, y) => x.onset_q - y.onset_q || x.pitch - y.pitch);
    for (const n of notes) {
      const last = out[out.length - 1];
      if (last && last.bar === bar && Math.abs((s.notes.find((m) => m.id === last.notes[0])?.onset_q ?? -1) - n.onset_q) < 1e-6) {
        if (!last.pitches.includes(n.pitch)) {
          last.pitches.push(n.pitch);
          last.notes.push(n.id);
        }
      } else out.push({ bar, notes: [n.id], pitches: [n.pitch] });
    }
  });
  return out;
}

/** A wait-mode take of a segment: the events as the Rust side sends them,
 * and what each key played does. */
function waitTake(s: SegmentView, h: TakeHandlers, done: () => void): (pitch: number) => void {
  const onsets = waitOnsets(s);
  let at = 0;
  let heard: number[] = [];
  let bar = -1;
  let count = 0;
  const tell = () => {
    const o = onsets[at];
    if (o.bar !== bar) {
      bar = o.bar;
      const b = s.cue.bars[bar];
      h.event({ event: "bar", index: bar, measure: b.measure, pass: b.pass });
    }
    h.event({ event: "wait_for", index: at, of: onsets.length, bar: o.bar, notes: o.notes, pitches: o.pitches, heard: [...heard] });
  };
  window.setTimeout(() => {
    h.event({ event: "opened", input: "computer keyboard" });
    h.event({ event: "ready" });
    if (onsets.length) tell();
  }, 50);
  return (pitch) => {
    h.event({ event: "note", count: ++count });
    const o = onsets[at];
    if (!o) return;
    if (!o.pitches.includes(pitch)) {
      h.event({ event: "wrong_key", pitch, index: at });
      return;
    }
    if (!heard.includes(pitch)) heard.push(pitch);
    if (o.pitches.some((p) => !heard.includes(p))) return tell();
    at++;
    heard = [];
    if (at < onsets.length) return tell();
    h.event({ event: "completed" });
    done();
  };
}

/** Takes across these segments, and the grade of the one played last. */
function progress(segments: SegmentSummary[]): { takes: number; last: string | null } {
  let takes = 0;
  let latest: SegmentSummary | null = null;
  for (const v of segments) {
    takes += v.takes;
    if (v.last_take !== null && (latest === null || v.last_take > latest.last_take!)) latest = v;
  }
  return { takes, last: latest?.last ?? null };
}

/** Lower case without accents. */
function fold(s: string): string {
  return s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

/** A stand-in for practice::catalogue::Query::arrange, enough for the
 * preview and the end-to-end test. */
function arrange(lib: Library, q: Query): number[] {
  const words = fold(q.text ?? "").split(/\s+/).filter(Boolean);
  const keep = (p: LibraryPiece) => {
    if (q.added !== null && q.added !== p.added) return false;
    if (q.levels.length && (p.level === null || !q.levels.includes(p.level))) return false;
    if (!q.tags.every((t) => p.tags.includes(t))) return false;
    const tags = p.tags.join(" ");
    const hay = fold([p.id ?? "", p.title, p.composer ?? "", p.collection ?? "", tags, tags.replace(/-/g, " ")].join(" "));
    return words.every((w) => hay.includes(w));
  };
  const surname = (c: string) => c.split(/\s+/).reverse().find((w) => !w.startsWith("(")) ?? c;
  const keys = (p: LibraryPiece): (number | string)[] => {
    const imported = p.id === null ? 1 : 0;
    const level = p.level ?? 99;
    switch (q.sort) {
      case "library":
        return [imported];
      case "level":
        return [imported, level];
      case "title":
        return [imported, fold(p.title)];
      case "composer":
        return [imported, fold(surname(p.composer ?? ""))];
      case "tempo":
        return [imported, p.tempo ?? Infinity];
      case "bars":
        return [imported, p.bars ?? Infinity];
      case "recent": {
        const last = Math.max(0, ...p.groups.flatMap((g) => g.variants.map((v) => v.last_take ?? 0)));
        return [-last, imported, level];
      }
    }
  };
  const cmp = (a: (number | string)[], b: (number | string)[]) => {
    for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return a[i] < b[i] ? -1 : 1;
    return 0;
  };
  return lib.pieces
    .map((p, i) => ({ p, i, k: keys(p) }))
    .filter(({ p }) => keep(p))
    .sort((a, b) => cmp(a.k, b.k) || a.i - b.i)
    .map(({ i }) => i);
}
