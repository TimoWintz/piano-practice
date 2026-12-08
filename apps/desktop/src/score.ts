// The score pane: Verovio engraves the whole piece with every bar numbered,
// the segment's bars are shaded, the hand a one-hand segment leaves out is
// greyed, the bar being played is marked during a take, and a take's
// results are drawn on the notes. Tapping a note or a bar reports where, for
// labelling; tapping a coloured note or a marker reports which, for the report.

import createVerovioModule from "verovio/wasm";
import { VerovioToolkit } from "verovio/esm";
import { engravedNotes, mapNotes, verovioQuery, type NoteMap } from "./notemap";
import { withAccidentals } from "./accidentals";
import type { Engraving, NoteEntry } from "./types";
import type { ScoreSpot } from "./label";

const SVG_NS = "http://www.w3.org/2000/svg";

let toolkit: Promise<VerovioToolkit> | null = null;
function getToolkit(): Promise<VerovioToolkit> {
  toolkit ??= createVerovioModule().then((m) => new VerovioToolkit(m));
  return toolkit;
}

export type NoteMarkStatus = "wrong" | "missed" | "unplayed";

/** A written note coloured by a take's result. */
export interface NoteMark {
  noteId: number;
  status: NoteMarkStatus;
  title: string;
}

/** A finding that has no written note: drawn above the bar at its beat. */
export interface Marker {
  key: string;
  kind: "extra" | "hesitation" | "stop" | "restart";
  /** Index of the written measure. */
  measure: number;
  beat: number;
  text: string;
  title: string;
}

export class ScoreView {
  private view: Engraving | null = null;
  private xml = "";
  private map: NoteMap | null = null;
  private notesById = new Map<number, NoteEntry>();
  private width = 0;
  private marks: NoteMark[] = [];
  private markers: Marker[] = [];
  /** Written measure the take is at, if one is running. */
  private now: number | null = null;
  private resizeTimer = 0;
  /** Called with the bar (and beat, for a note) the player clicked. */
  onSpot: ((spot: ScoreSpot) => void) | null = null;
  /** Called, outside labelling, with a take's mark the player tapped. */
  onMark: ((target: { noteId?: number; markerKey?: string }) => void) | null = null;
  /** How far from a note a tap still hits it: wider for a finger. */
  private reach = 14;
  /** Engraved large, for reading while playing. */
  private large = false;
  /** The layout for the size last asked for, once drawn. */
  private layout: Promise<void> = Promise.resolve();
  /** Serialises renders so concurrent calls never interleave on the shared Verovio toolkit. */
  private renderQueue: Promise<void> = Promise.resolve();

  constructor(private el: HTMLElement) {
    new ResizeObserver(() => {
      clearTimeout(this.resizeTimer);
      this.resizeTimer = window.setTimeout(() => {
        // A hidden pane (the pieces are shown) has no width to lay out for.
        if (this.view && this.el.clientWidth > 0 && Math.abs(this.el.clientWidth - this.width) >= 24) void this.render();
      }, 200);
    }).observe(el);
    el.addEventListener("pointerdown", (e) => (this.reach = e.pointerType === "mouse" ? 14 : 32));
    el.addEventListener("click", (e) => this.click(e));
  }

  /** Whether clicks on the score place slips (changes the cursor). */
  set picking(on: boolean) {
    this.el.classList.toggle("picking", on);
  }

  get picking(): boolean {
    return this.el.classList.contains("picking");
  }

  /** Engrave the score large, for a take, or back at its usual size. The
   * promise settles once it is drawn at that size, in view. */
  setLarge(on: boolean): Promise<void> {
    if (on === this.large) return this.layout;
    this.large = on;
    this.layout = this.view
      ? this.render().then(
          () => (this.now === null ? this.scrollToSegment() : this.drawNow(true)),
          (e) => this.status(`Could not engrave the score: ${e}`),
        )
      : Promise.resolve();
    return this.layout;
  }

  private status(text: string) {
    this.el.innerHTML = "";
    const d = document.createElement("div");
    d.className = "status";
    d.textContent = text;
    this.el.append(d);
  }

  async show(view: Engraving): Promise<void> {
    const newScore = view.xml !== this.xml;
    this.view = view;
    this.marks = [];
    this.markers = [];
    this.now = null;
    if (newScore) this.status("Engraving the score…");
    try {
      await this.render();
    } catch (e) {
      this.status(`Could not engrave the score: ${e}`);
      return;
    }
    // A new score with nothing shaded (a preview) opens at its first bar.
    if (newScore && !view.bars.length) this.el.scrollTop = 0;
    else this.scrollToSegment();
  }

  private render(): Promise<void> {
    const next = this.renderQueue.then(() => this.doRender());
    this.renderQueue = next.catch(() => {});
    return next;
  }

  private async doRender(): Promise<void> {
    const tk = await getToolkit();
    const view = this.view;
    if (!view) return;
    const width = Math.max(this.el.clientWidth, 320);
    this.width = width;
    // The page is as wide as the pane, in Verovio's units: the same number
    // of bars per line at any window size, and larger when large.
    const units = this.large ? 1700 : 2100;
    const scale = Math.max(26, Math.min(90, Math.round((width * 100) / units)));
    tk.setOptions({
      scale,
      pageWidth: Math.round((width * 100) / scale),
      pageHeight: 60000,
      adjustPageHeight: true,
      breaks: "auto",
      header: "none",
      footer: "none",
      mnumInterval: 1,
      svgAdditionalAttribute: ["measure@n", "staff@n"],
      pageMarginLeft: 40,
      pageMarginRight: 40,
      pageMarginTop: 60,
      pageMarginBottom: 40,
    });
    const fresh = view.xml !== this.xml;
    if (fresh) {
      if (!tk.loadData(withAccidentals(view.xml))) throw new Error("Verovio could not read this score");
      this.xml = view.xml;
    } else {
      tk.redoLayout();
    }
    let svg = "";
    for (let p = 1; p <= tk.getPageCount(); p++) svg += tk.renderToSVG(p);
    this.el.innerHTML = svg;
    if (fresh || !this.map) {
      tk.renderToTimemap();
      this.map = mapNotes(view.notes, engravedNotes(this.el, verovioQuery(tk)));
      if (this.map.unmatchedNotes.length || this.map.unmatchedEngraved.length) {
        console.warn("notes not found on the engraving", this.map.unmatchedNotes, this.map.unmatchedEngraved);
      }
    }
    this.notesById = new Map(view.notes.map((n) => [n.id, n]));
    this.shade();
    this.dimOtherHand();
    this.drawMarks();
    this.drawNow(false);
  }

  private measures(): SVGGElement[] {
    return [...this.el.querySelectorAll<SVGGElement>("g.measure")];
  }

  private shade() {
    const view = this.view!;
    const ms = this.measures();
    for (const b of view.bars) {
      const m = ms[b.measure];
      if (!m) continue;
      const box = staffBox(m);
      const pad = box.height * 0.12;
      const r = document.createElementNS(SVG_NS, "rect");
      r.setAttribute("x", String(box.x));
      r.setAttribute("y", String(box.y - pad));
      r.setAttribute("width", String(box.width));
      r.setAttribute("height", String(box.height + 2 * pad));
      r.setAttribute("class", "band");
      m.insertBefore(r, m.firstChild);
    }
  }

  /** Mark the bar a take is at (a written measure index), and keep it in
   * view; null clears the mark. */
  setNow(measure: number | null) {
    this.now = measure;
    this.drawNow(true);
  }

  private drawNow(scroll: boolean) {
    this.el.querySelectorAll(".now-bar").forEach((r) => r.remove());
    if (this.now === null) return;
    const m = this.measures()[this.now];
    if (!m) return;
    const box = staffBox(m);
    const pad = box.height * 0.12;
    const r = document.createElementNS(SVG_NS, "rect");
    r.setAttribute("x", String(box.x));
    r.setAttribute("y", String(box.y - pad));
    r.setAttribute("width", String(box.width));
    r.setAttribute("height", String(box.height + 2 * pad));
    r.setAttribute("class", "now-bar");
    // Above the segment's shading, below the notes.
    m.insertBefore(r, m.querySelector(":scope > .band")?.nextSibling ?? m.firstChild);
    if (!scroll) return;
    const s = m.getBoundingClientRect();
    const v = this.el.getBoundingClientRect();
    if (this.large) {
      // While playing, the line being played stays at the top, with the
      // next one below it to read ahead. By the line, not the bar, whose
      // top moves with its highest note: no scrolling within a line.
      const line = m.closest("g.system") ?? m;
      const top = line.getBoundingClientRect().top;
      if (top < v.top || top - v.top > v.height * 0.3) this.scrollToTop(line, "smooth");
    } else if (s.top < v.top || s.bottom > v.bottom) m.scrollIntoView({ block: "center", behavior: "smooth" });
  }

  private scrollToTop(m: Element, behavior: ScrollBehavior) {
    const top = this.el.scrollTop + m.getBoundingClientRect().top - this.el.getBoundingClientRect().top - 16;
    this.el.scrollTo({ top: Math.max(0, top), behavior });
  }

  /** Grey the notes the player does not play: an accompaniment part's,
   * and the other hand's in a one-hand segment, with the stems, beams and
   * chords that hold only those notes. */
  private dimOtherHand() {
    const view = this.view!;
    const hands = view.hands ?? "both";
    const dim = view.notes.filter((n) => n.accompaniment || (hands !== "both" && n.hand !== hands));
    if (!dim.length) return;
    for (const n of dim) this.noteEl(n.id)?.classList.add("other-hand");
    for (const g of this.el.querySelectorAll<SVGGElement>("g.chord, g.beam, g.tuplet")) {
      const notes = [...g.querySelectorAll("g.note")];
      if (notes.length && notes.every((n) => n.classList.contains("other-hand"))) g.classList.add("other-hand");
    }
  }

  private scrollToSegment() {
    const first = this.view && this.measures()[this.view.bars[0]?.measure ?? -1];
    if (!first) return;
    if (this.large) this.scrollToTop(first.closest("g.system") ?? first, "auto");
    else first.scrollIntoView({ block: "center" });
  }

  private noteEl(noteId: number): SVGGElement | null {
    const id = this.map?.toSvg.get(noteId);
    return id ? this.el.querySelector<SVGGElement>(`#${CSS.escape(id)}`) : null;
  }

  /** Show a take's results; an empty list clears them. */
  setResults(marks: NoteMark[], markers: Marker[]) {
    this.marks = marks;
    this.markers = markers;
    this.drawMarks();
  }

  private drawMarks() {
    this.el.querySelectorAll(".mk").forEach((m) => m.remove());
    this.el.querySelectorAll("g.note[class*='n-']").forEach((n) => {
      n.classList.remove("n-wrong", "n-missed", "n-unplayed");
    });
    for (const mark of this.marks) {
      const n = this.noteEl(mark.noteId);
      if (!n) continue;
      n.classList.add(`n-${mark.status}`);
      const t = document.createElementNS(SVG_NS, "title");
      t.setAttribute("class", "mk");
      t.textContent = mark.title;
      n.prepend(t);
    }
    const ms = this.measures();
    for (const mk of this.markers) {
      const m = ms[mk.measure];
      if (!m) continue;
      const box = m.getBBox();
      const h = Math.max(box.height, 600);
      const x = this.xForBeat(mk.measure, mk.beat, box);
      const g = document.createElementNS(SVG_NS, "g");
      g.setAttribute("class", `mk marker marker-${mk.kind}`);
      g.dataset.key = mk.key;
      const line = document.createElementNS(SVG_NS, "line");
      line.setAttribute("x1", String(x));
      line.setAttribute("x2", String(x));
      line.setAttribute("y1", String(box.y - h * 0.06));
      line.setAttribute("y2", String(box.y + box.height));
      const text = document.createElementNS(SVG_NS, "text");
      text.setAttribute("x", String(x));
      text.setAttribute("y", String(box.y - h * 0.09));
      text.setAttribute("font-size", String(Math.round(h * 0.1)));
      text.textContent = mk.text;
      const title = document.createElementNS(SVG_NS, "title");
      title.textContent = mk.title;
      g.append(title, line, text);
      m.append(g);
    }
  }

  /** Horizontal place of a beat in a bar, from the notes engraved there. */
  private xForBeat(measure: number, beat: number, box: DOMRect): number {
    const points: [number, number][] = [];
    for (const n of this.view!.notes) {
      if (n.measure !== measure) continue;
      const el = this.noteEl(n.id);
      const head = el?.querySelector<SVGGElement>(".notehead") ?? el;
      if (!head) continue;
      const b = head.getBBox();
      points.push([n.beat, b.x + b.width / 2]);
    }
    const info = this.view!.score_bars[measure];
    const beats = info ? (info.length_q * info.beat_type) / 4 : 4;
    if (points.length === 0) return box.x + ((beat - 1) / beats) * box.width;
    points.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
    // One x per beat: the leftmost head (chords and both hands).
    const uniq: [number, number][] = [];
    for (const p of points) {
      const last = uniq[uniq.length - 1];
      if (last && Math.abs(last[0] - p[0]) < 1e-6) last[1] = Math.min(last[1], p[1]);
      else uniq.push([...p]);
    }
    uniq.push([beats + 1, box.x + box.width]);
    if (beat <= uniq[0][0]) {
      const [b0, x0] = uniq[0];
      const [b1, x1] = uniq[1];
      return x0 - ((b0 - beat) * (x1 - x0)) / Math.max(b1 - b0, 1e-6);
    }
    for (let i = 1; i < uniq.length; i++) {
      const [b0, x0] = uniq[i - 1];
      const [b1, x1] = uniq[i];
      if (beat <= b1) return x0 + ((beat - b0) / (b1 - b0)) * (x1 - x0);
    }
    return box.x + box.width;
  }

  /** Bring a note or marker into view and make it blink. */
  flash(target: { noteId?: number; markerKey?: string }) {
    const el =
      target.noteId !== undefined
        ? this.noteEl(target.noteId)
        : this.el.querySelector<SVGGElement>(`.marker[data-key="${CSS.escape(target.markerKey ?? "")}"]`);
    if (!el) return;
    el.scrollIntoView({ block: "center", behavior: "smooth" });
    el.classList.remove("flash");
    // Restart the animation.
    void (el as unknown as HTMLElement).getBoundingClientRect();
    el.classList.add("flash");
  }

  private click(e: MouseEvent) {
    if (!this.view) return;
    const target = e.target as Element;
    if (!this.picking) {
      this.clickMark(target, e.clientX, e.clientY);
      return;
    }
    if (!this.onSpot) return;
    // Blank paper between the staff lines belongs to the bar around it.
    const m =
      target.closest("g.measure") ??
      this.measures().find((g) => {
        const r = g.getBoundingClientRect();
        return e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom;
      }) ??
      null;
    // A click on a note, or close enough to one in the same bar.
    let note = target.closest("g.note");
    if (!note && m) note = nearest(m.querySelectorAll("g.note"), e.clientX, e.clientY, this.reach);
    const noteId = note ? this.map?.toNote.get(note.id) : undefined;
    const n = noteId !== undefined ? this.notesById.get(noteId) : undefined;
    if (n) {
      this.onSpot({ bar: n.bar, beat: n.beat });
      return;
    }
    if (!m) return;
    const index = this.measures().indexOf(m as SVGGElement);
    const info = this.view.score_bars[index];
    if (info) this.onSpot({ bar: info.label });
  }

  /** A tap on a coloured note or a marker, or near enough to one. */
  private clickMark(target: Element, x: number, y: number) {
    if (!this.onMark || (!this.marks.length && !this.markers.length)) return;
    // A marker's line runs the bar's height, past the notes: near a
    // coloured note, the note wins.
    const hit =
      target.closest(".marker, g.note.n-wrong, g.note.n-missed") ??
      nearest(this.el.querySelectorAll("g.note.n-wrong, g.note.n-missed"), x, y, this.reach) ??
      nearest(this.el.querySelectorAll(".marker"), x, y, this.reach);
    if (!hit) return;
    if (hit.classList.contains("marker")) {
      this.onMark({ markerKey: (hit as SVGGElement).dataset.key });
      return;
    }
    const noteId = this.map?.toNote.get(hit.id);
    if (noteId !== undefined) this.onMark({ noteId });
  }
}

/** The box of a bar's staff lines, leaving out what sticks out of them. */
function staffBox(m: SVGGElement): DOMRect {
  const lines = [...m.querySelectorAll<SVGGraphicsElement>("g.staff > path")];
  if (!lines.length) return m.getBBox();
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const l of lines) {
    const b = l.getBBox();
    x0 = Math.min(x0, b.x);
    y0 = Math.min(y0, b.y);
    x1 = Math.max(x1, b.x + b.width);
    y1 = Math.max(y1, b.y + b.height);
  }
  return new DOMRect(x0, y0, x1 - x0, y1 - y0);
}

/** The element whose box is nearest to a point, within `max` pixels. */
function nearest(els: NodeListOf<Element>, x: number, y: number, max: number): Element | null {
  let best: Element | null = null;
  let dist = max;
  els.forEach((el) => {
    const r = el.getBoundingClientRect();
    const dx = Math.max(r.left - x, 0, x - r.right);
    const dy = Math.max(r.top - y, 0, y - r.bottom);
    const d = Math.hypot(dx, dy);
    if (d <= dist) {
      dist = d;
      best = el;
    }
  });
  return best;
}
