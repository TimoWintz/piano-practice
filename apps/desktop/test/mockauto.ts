// Auto schedule in the browser preview: a small stand-in for
// crates/schedule and the planner, enough to try the session flow and to
// drive the end-to-end test. It plans from the open profile's library:
//
// - the first segment of the first scheduled piece opens with a cold
//   review; its second is in acquisition at both hands 60 %, with wait mode
//   suggested (a completed wait-mode pass returns it to timed 60 %); the
//   segments of the other pieces are new, probed cold first;
// - a Maintaining piece gets reviews only;
// - once nothing is left, a play-through closes the session, and a session
//   that runs dry offers extras instead.
//
// Like the planner, it keeps no queue: each answer looks at what is left.

import type { Action, Hands, Home, Library, LibraryPiece, SegmentGroup, SegmentSummary, SessionView, StepKind, StepView } from "../src/types";

export interface AutoContext {
  library(): Promise<Library>;
  /** A take recorded in the open profile, by id: its segment and grade. */
  take(id: number): { segment: number; grade: string | null } | undefined;
  setTargetTempo(id: number, bpm: number): Promise<unknown>;
  archiveSegment(id: number): Promise<unknown>;
  /** Minutes of takes this week, and today. */
  minutes(): { week: number; today: number };
}

type Phase = StepView["phase"];

interface Step {
  hands: Hands;
  pct: number;
}

const LADDER: Step[] = [
  { hands: "right", pct: 60 },
  { hands: "left", pct: 60 },
  { hands: "right", pct: 80 },
  { hands: "left", pct: 80 },
  { hands: "both", pct: 60 },
  { hands: "both", pct: 80 },
  { hands: "both", pct: 100 },
];

const label = (s: Step) => `${s.hands === "both" ? "Both" : s.hands === "right" ? "RH" : "LH"} ${s.pct}%`;

interface Block {
  base: number;
  kind: StepKind;
  phase: Phase;
  step: Step;
  takes: number;
  wait: boolean;
  chosen: boolean;
  reason: string;
}

interface Scheduled {
  piece: LibraryPiece;
  group: SegmentGroup;
  base: SegmentSummary;
  /** Its place in the piece; -1 in a piece after the first. */
  index: number;
}

/** Per profile: what was played today, skipped today, and each segment's
 * ladder step. */
export interface AutoDay {
  played: Set<number>;
  skipped: Set<number>;
  ladder: Map<number, Step>;
  waitDone: Set<number>;
}

export function newDay(): AutoDay {
  return { played: new Set(), skipped: new Set(), ladder: new Map(), waitDone: new Set() };
}

/** A session as the preview keeps it across a reload. */
export interface SessionState {
  budget: number;
  started: number;
  takes: number[];
  items: number[];
  block: Block | null;
  ended: SessionView["end"];
  closed: boolean;
  dry: boolean;
}

export class MockSession {
  started = Date.now();
  takes: number[] = [];
  items = new Set<number>();
  block: Block | null = null;
  ended: SessionView["end"] = null;
  closed = false;
  dry = false;

  constructor(
    readonly ctx: AutoContext,
    readonly day: AutoDay,
    readonly budget: number,
  ) {}

  state(): SessionState {
    const { budget, started, takes, block, ended, closed, dry } = this;
    return { budget, started, takes: [...takes], items: [...this.items], block, ended, closed, dry };
  }

  /** The session kept before a reload, under way again. */
  static resume(ctx: AutoContext, day: AutoDay, k: SessionState): MockSession {
    const s = new MockSession(ctx, day, k.budget);
    Object.assign(s, { started: k.started, takes: [...k.takes], items: new Set(k.items), block: k.block, ended: k.ended, closed: k.closed, dry: k.dry });
    return s;
  }

  private async scheduled(): Promise<Scheduled[]> {
    const lib = await this.ctx.library();
    return lib.pieces
      .filter((p) => p.added && p.status !== "paused")
      .flatMap((piece, n) =>
        piece.groups.map((group, index) => ({ piece, group, index: n === 0 ? index : -1, base: group.variants.find((v) => v.id === group.id) ?? group.variants[0] })),
      );
  }

  remaining(): number {
    return Math.max(0, this.budget * 60 - (Date.now() - this.started) / 1000);
  }

  private variant(s: Scheduled, step: Step): SegmentSummary | undefined {
    return s.group.variants.find((v) => v.hands === step.hands && v.tempo_percent === step.pct);
  }

  private ladderOf(s: Scheduled): Step[] {
    return LADDER.filter((x) => this.variant(s, x));
  }

  /** What each scheduled segment would be offered as now, if anything. */
  private candidate(s: Scheduled): Block | null {
    const id = s.group.id;
    if (this.day.skipped.has(id) || this.day.played.has(id)) return null;
    const active = s.piece.status === "active";
    if (s.index === 0) return { base: id, kind: "cold_review", phase: "core", step: { hands: "both", pct: 100 }, takes: 0, wait: false, chosen: false, reason: "Cold review · last reviewed 3 days ago" };
    if (!active) return null;
    if (s.index === 1) {
      const step = this.day.ladder.get(id) ?? { hands: "both", pct: 60 };
      const wait = !this.day.waitDone.has(id) && step.pct === 60;
      return { base: id, kind: "acquisition", phase: "core", step, takes: 0, wait, chosen: false, reason: `Acquisition · ${label(step)}${wait ? " · wait mode suggested" : ""}` };
    }
    return { base: id, kind: "probe", phase: "core", step: { hands: "both", pct: 100 }, takes: 0, wait: false, chosen: false, reason: "New segment · cold probe" };
  }

  private closer(all: Scheduled[]): Block | null {
    const s = all.find((x) => x.index === 0);
    if (!s) return null;
    return { base: s.group.id, kind: "play_through", phase: "closer", step: { hands: "both", pct: 100 }, takes: 0, wait: false, chosen: false, reason: "Play-through · graduated segment" };
  }

  /** The step on offer, starting the next block when one is over. */
  private async next(): Promise<{ block: Block; s: Scheduled } | null> {
    const all = await this.scheduled();
    const find = (b: Block) => all.find((x) => x.group.id === b.base);
    if (this.block) {
      const b = this.block;
      const s = find(b);
      const over = !s || this.day.skipped.has(b.base) || (b.kind === "acquisition" ? b.takes >= 2 : b.takes >= 1);
      if (!over) return { block: b, s: s! };
      this.block = null;
      if (b.phase === "closer" || b.phase === "extra") {
        this.ended = b.phase === "closer" && !this.dry ? "closed" : "nothing_to_offer";
        return null;
      }
    }
    if (this.ended) return null;
    if (this.remaining() < 20) {
      this.ended = "budget_spent";
      return null;
    }
    const first = this.takes.length === 0;
    for (const s of all) {
      const c = this.candidate(s);
      if (c) {
        if (first && c.kind === "cold_review") {
          c.phase = "opener";
          c.reason = `Opener · ${c.reason}`;
        }
        this.block = c;
        return { block: c, s };
      }
    }
    // Nothing left: close with a play-through once (as if the closing
    // minutes had come), then run dry.
    const closer = this.takes.length && !this.closed ? this.closer(all) : null;
    if (closer) {
      this.closed = true;
      this.block = closer;
      return { block: closer, s: find(closer)! };
    }
    this.dry = true;
    this.ended = "nothing_to_offer";
    return null;
  }

  private async extras(): Promise<StepView[]> {
    if (this.ended !== "nothing_to_offer") return [];
    const all = await this.scheduled();
    const out: StepView[] = [];
    const first = all.find((x) => x.index === 0 && !this.day.skipped.has(x.group.id));
    if (first) out.push(this.view(first, { base: first.group.id, kind: "play_through", phase: "extra", step: { hands: "both", pct: 100 }, takes: 0, wait: false, chosen: false, reason: "Extra · Play-through · graduated segment" }, false));
    // Never one skipped for today.
    const learning = all.find((x) => x.index === 1 && x.piece.status === "active" && !this.day.skipped.has(x.group.id));
    if (learning) {
      const step = this.day.ladder.get(learning.group.id) ?? { hands: "both", pct: 60 };
      out.push(this.view(learning, { base: learning.group.id, kind: "acquisition", phase: "extra", step, takes: 0, wait: false, chosen: false, reason: `Extra · Acquisition · ${label(step)}` }, false));
    }
    return out;
  }

  private view(s: Scheduled, b: Block, controls: boolean): StepView {
    const ladder = this.ladderOf(s);
    const v = this.variant(s, b.step) ?? s.base;
    const onLadder = b.kind === "acquisition" || b.kind === "repair" || b.kind === "probe";
    const cold = b.kind === "cold_review" || b.kind === "probe";
    const top = b.step.hands === "both" && b.step.pct === 100;
    return {
      item_id: v.id,
      base_id: s.group.id,
      piece_title: s.piece.title,
      name: s.base.name,
      spec: s.group.spec,
      kind: b.kind,
      phase: b.phase,
      hands: b.step.hands,
      tempo_percent: b.step.pct,
      cold,
      metronome: !cold && b.kind !== "play_through" && !b.wait && !top,
      wait_mode: b.wait && !cold,
      take_secs: 30,
      est_secs: b.kind === "acquisition" ? 90 : 30,
      reason: b.chosen ? `${b.kind === "repair" ? "Repair" : "Acquisition"} · ${label(b.step)} (chosen)` : b.reason,
      target_bpm: s.base.target_bpm,
      tempo_bpm: Math.round((s.base.target_bpm * b.step.pct) / 100),
      ladder: controls && onLadder ? ladder.map((x) => ({ hands: x.hands, tempo_percent: x.pct, label: label(x), current: x.hands === b.step.hands && x.pct === b.step.pct })) : [],
      can_step_up: controls && (b.kind === "acquisition" || b.kind === "repair") && !top,
      can_step_down: controls && (b.kind === "probe" || (onLadder && ladder.findIndex((x) => x.hands === b.step.hands && x.pct === b.step.pct) > 0)),
      can_archive: s.group.spec !== "all",
    };
  }

  async show(): Promise<SessionView> {
    const n = await this.next();
    const lib = await this.ctx.library();
    const suggest = lib.pieces.filter((p) => p.added).every((p) => p.status === "paused");
    const extras = n ? [] : await this.extras();
    const message = n
      ? null
      : this.ended === "closed"
        ? "That's the session. Well played."
        : this.ended === "budget_spent"
          ? "Time's up for this session."
          : suggest
            ? "Nothing to practise: every piece is paused."
            : "All caught up for today.";
    return {
      budget_secs: this.budget * 60,
      remaining_secs: this.remaining(),
      takes: this.takes.length,
      items: this.items.size,
      step: n ? this.view(n.s, n.block, true) : null,
      end: n ? null : this.ended,
      message,
      extras,
      suggest_activate: suggest,
      hint: !n && this.ended === "nothing_to_offer" && !suggest && !lib.pieces.some((p) => p.added && p.status === "active") ? "Mark a piece Active to learn something new." : null,
      skipped: this.day.skipped.size,
    };
  }

  async act(a: Action): Promise<SessionView> {
    const n = a.action === "record" || a.action === "extra" ? null : await this.next();
    const need = () => {
      if (!n) throw new Error("no step is on offer");
      return n;
    };
    switch (a.action) {
      case "record": {
        if (this.takes.includes(a.take_id)) break;
        const t = this.ctx.take(a.take_id);
        if (!t) throw new Error(`no take ${a.take_id}`);
        this.takes.push(a.take_id);
        const all = await this.scheduled();
        const s = all.find((x) => x.group.variants.some((v) => v.id === t.segment));
        if (!s) break;
        this.items.add(s.group.id);
        this.day.played.add(s.group.id);
        const b = this.block;
        if (b && b.base === s.group.id) {
          b.takes++;
          if (b.wait && t.grade === "ungraded") {
            // A completed wait-mode pass: back to timed 60 %.
            this.day.waitDone.add(b.base);
            b.wait = false;
            b.reason = `Acquisition · ${label(b.step)}`;
            b.takes = 0;
          }
        } else this.block = null;
        break;
      }
      case "skip":
        this.day.skipped.add(need().block.base);
        this.block = null;
        break;
      case "step_up":
      case "step_down":
      case "choose": {
        const { block: b, s } = need();
        const ladder = this.ladderOf(s);
        const i = ladder.findIndex((x) => x.hands === b.step.hands && x.pct === b.step.pct);
        let to: Step | undefined;
        if (a.action === "choose") to = ladder.find((x) => x.hands === a.hands && x.pct === a.tempo_percent);
        else if (a.action === "step_up") to = b.kind === "probe" ? undefined : ladder[i + 1];
        else to = b.kind === "probe" ? ladder[0] : ladder[i - 1];
        if (!to) throw new Error("there is no such step on this segment's ladder");
        if (b.kind === "probe") b.kind = "acquisition";
        b.step = to;
        b.chosen = true;
        b.wait = false;
        this.day.ladder.set(b.base, to);
        break;
      }
      case "tempo": {
        const { block: b } = need();
        await this.ctx.setTargetTempo(b.base, a.bpm);
        // Re-plan: a step not yet played is looked at afresh.
        if (!b.takes) this.block = null;
        break;
      }
      case "archive": {
        const { block: b, s } = need();
        if (s.group.spec === "all") throw new Error("a whole piece cannot be archived; pause the piece instead");
        await this.ctx.archiveSegment(b.base);
        this.block = null;
        break;
      }
      case "extra": {
        const offered = await this.extras();
        const e = offered.find((x) => x.base_id === a.base_id && x.kind === a.kind);
        if (!e) throw new Error("that extra is no longer on offer");
        this.ended = null;
        this.block = { base: e.base_id, kind: e.kind, phase: "extra", step: { hands: e.hands, pct: e.tempo_percent }, takes: 0, wait: false, chosen: false, reason: e.reason };
        if (e.kind === "acquisition") this.day.played.delete(e.base_id);
        break;
      }
    }
    return this.show();
  }
}

export async function mockHome(ctx: AutoContext, day: AutoDay): Promise<Home> {
  const lib = await ctx.library();
  const added = lib.pieces.filter((p) => p.added && p.piece_id !== null);
  const order = { active: 0, maintaining: 1, paused: 2 };
  const pieces = added
    .map((p) => {
      const n = p.groups.length;
      // The first segment is solid, the second being learnt, the rest new.
      const health = { not_started: Math.max(0, n - 2), learning: n > 1 ? 1 : 0, solid: n > 0 ? 1 : 0, needs_refresh: 0 };
      return { piece_id: p.piece_id!, title: p.title, status: p.status, health };
    })
    .sort((a, b) => order[a.status] - order[b.status]);
  const health = { not_started: 0, learning: 0, solid: 0, needs_refresh: 0 };
  for (const p of pieces.filter((x) => x.status !== "paused")) {
    for (const k of Object.keys(health) as (keyof typeof health)[]) health[k] += p.health[k];
  }
  const m = ctx.minutes();
  return {
    health,
    weekly_minutes: m.week,
    today_minutes: m.today,
    pieces,
    empty: !pieces.length ? "no_pieces" : pieces.every((p) => p.status === "paused") ? "all_paused" : null,
    skipped_today: day.skipped.size,
    budgets: [10, 15, 20, 30],
    default_budget: 15,
  };
}
