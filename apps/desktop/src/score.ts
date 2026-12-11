// The score pane: Verovio engraves the whole piece with every bar numbered,
// the segment's bars are shaded, the hand a one-hand segment leaves out is
// greyed, the bar being played is marked during a take, and a take's
// results are drawn on the notes. During a take only the segment's bars
// are shown, engraved large, two lines at a time: the one being played and
// the next, in two places that take turns, so the score never scrolls while
// playing. In wait mode the notes the score waits for are lit, with a
// cursor that glides along the line to them, and flash red at a wrong key.
// Each size is engraved once (the take's ahead of time) and kept,
// and the shading and marks are redrawn on it. Tapping a note or a bar
// reports where, for labelling; tapping a coloured note or a marker reports
// which, for the report.

import createVerovioModule from "verovio/wasm";
import { VerovioToolkit } from "verovio/esm";
import { elementId, engravable, mapNotes } from "./notemap";
import type { Engraving, Marker, NoteEntry, NoteMark } from "./types";
import type { ScoreSpot } from "./label";

const SVG_NS = "http://www.w3.org/2000/svg";

let toolkit: Promise<VerovioToolkit> | null = null;
function getToolkit(): Promise<VerovioToolkit> {
  toolkit ??= createVerovioModule().then((m) => new VerovioToolkit(m));
  return toolkit;
}

/** A take's mark or marker on the score: a written note, or a finding
 * drawn above its bar. */
export type ScoreTarget = { note: number } | { finding: number };

/** One engraving of the open score at one size: its pages, kept while the
 * other size is shown, so going back and forth draws nothing anew. */
interface Layer {
  pages: HTMLDivElement;
  /** What it was engraved for: the score as loaded, the size and the bars. */
  key: string;
  width: number;
  /** Written index of its first bar: a take's has only the segment's bars. */
  first: number;
  measures: SVGGElement[];
  /** A take's layer: where its lines are, measured once it is in the pane. */
  rows?: Rows;
}

/** The lines of a take's layer, and the two places they take turns in:
 * even lines above, odd ones below. In the page's units. */
interface Rows {
  svg: SVGSVGElement;
  lines: { g: SVGGElement; y: number; height: number }[];
  /** Where a line goes: the bottom of the upper place, the top of the
   * lower one, so the two lines in view are always as far apart. */
  bottom: number;
  top: number;
  /** The page cut to the two places: its viewBox and height in pixels. */
  viewBox: string;
  height: number;
}

type Size = "normal" | "large";

export class ScoreView {
  private view: Engraving | null = null;
  private xml = "";
  /** Counts scores loaded into the toolkit: each load makes new ids. */
  private loads = 0;
  /** The bars the toolkit lays out (Verovio's measureRange), "" for all. */
  private selected = "";
  private notesById = new Map<number, NoteEntry>();
  /** The id each written note's drawing has (see notemap.ts), both ways. */
  private svgIds = new Map<number, string>();
  private noteOfSvg = new Map<string, number>();
  private layers: Partial<Record<Size, Layer>> = {};
  /** The layer in the pane, if one is. */
  private shown: Layer | null = null;
  private marks: NoteMark[] = [];
  private markers: Marker[] = [];
  /** Written measure the take is at, if one is running. */
  private now: number | null = null;
  /** The line of the take's layer the take is at, kept once it ends. */
  private line = 0;
  /** In wait mode, the notes the take waits for, and those of them played. */
  private expected: number[] = [];
  private heard: number[] = [];
  private wrongTimer = 0;
  private resizeTimer = 0;
  private prepareTimer = 0;
  /** Called with the bar (and beat, for a note) the player clicked. */
  onSpot: ((spot: ScoreSpot) => void) | null = null;
  /** Called, outside labelling, with a take's mark the player tapped. */
  onMark: ((target: ScoreTarget) => void) | null = null;
  /** How far from a note a tap still hits it: wider for a finger. */
  private reach = 14;
  /** Engraved large, for reading while playing. */
  private large = false;
  /** The layout for the size last asked for, once drawn. */
  private layout: Promise<void> = Promise.resolve();
  /** Serialises renders so concurrent calls never interleave on the shared Verovio toolkit. */
  private renderQueue: Promise<void> = Promise.resolve();

  /** `largeWidth`: how wide the pane will be during a take, for engraving
   * the take's layer ahead of it. */
  constructor(
    private el: HTMLElement,
    private largeWidth: () => number = () => el.clientWidth,
  ) {
    new ResizeObserver(() => {
      clearTimeout(this.resizeTimer);
      this.resizeTimer = window.setTimeout(() => {
        // A hidden pane (the pieces are shown) has no width to lay out for.
        if (this.view && this.el.clientWidth > 0 && !fits(this.shown, this.el.clientWidth)) void this.render();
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

  /** Show the score large, for a take (the segment's bars only), or back at
   * its usual size. Each size is engraved once and kept, so a take neither
   * starts nor ends with the whole score engraved again. The promise
   * settles once it is drawn at that size, in view. */
  setLarge(on: boolean): Promise<void> {
    if (on === this.large) return this.layout;
    this.large = on;
    if (on) this.line = 0;
    this.layout = this.view
      ? this.render().then(
          () => (this.now === null ? this.scrollToSegment() : this.drawNow(true)),
          (e) => this.status(`Could not engrave the score: ${e}`),
        )
      : Promise.resolve();
    return this.layout;
  }

  private status(text: string) {
    this.shown = null;
    const d = document.createElement("div");
    d.className = "status";
    d.textContent = text;
    this.el.replaceChildren(d);
  }

  async show(view: Engraving): Promise<void> {
    const newScore = view.xml !== this.xml;
    this.view = view;
    this.marks = [];
    this.markers = [];
    this.now = null;
    this.line = 0;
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
    if (!this.large) this.prepareLarge();
    return next;
  }

  /** Engrave the take's layer while nothing else happens, so Record does
   * not wait for it. */
  private prepareLarge() {
    clearTimeout(this.prepareTimer);
    this.prepareTimer = window.setTimeout(() => {
      const view = this.view;
      if (!view?.bars.length || this.large) return;
      this.renderQueue = this.renderQueue
        .then(async () => {
          if (this.view !== view || this.large) return;
          this.layerFor(await getToolkit(), view, "large", this.largeWidth());
        })
        .catch(() => {});
    }, 400);
  }

  private async doRender(): Promise<void> {
    const tk = await getToolkit();
    const view = this.view;
    if (!view) return;
    const size = this.large ? "large" : "normal";
    const kept = this.layers[size];
    const layer = this.layerFor(tk, view, size, this.el.clientWidth);
    if (layer !== kept && size === "normal") {
      // Every note of the table should be drawn. Notes drawn that the table
      // has not (grace notes, which are not played for a grade) are expected.
      const missing = mapNotes(view.notes, layer.pages).unmatchedNotes;
      if (missing.length) console.warn("notes not found on the engraving", missing);
    }
    this.notesById = new Map(view.notes.map((n) => [n.id, n]));
    this.svgIds = new Map(view.notes.map((n) => [n.id, elementId(n.element)]));
    this.noteOfSvg = new Map(view.notes.map((n) => [elementId(n.element), n.id]));
    if (this.shown !== layer) {
      this.el.replaceChildren(layer.pages);
      this.shown = layer;
    }
    this.decorate();
  }

  /** The layer of this size for the view, engraved now unless the one kept
   * still fits. */
  private layerFor(tk: VerovioToolkit, view: Engraving, size: Size, paneWidth: number): Layer {
    if (view.xml !== this.xml) {
      // A new score: its ids are new, and nothing kept is of use.
      this.layers = {};
      this.shown = null;
    }
    const width = Math.max(paneWidth, 320);
    const range = size === "large" ? barRange(view) : null;
    const kept = this.layers[size];
    if (view.xml === this.xml && kept && kept.key === layerKey(this.loads, size, range) && fits(kept, width)) return kept;
    // The page is as wide as the pane, in Verovio's units: the same number
    // of bars per line at any window size, and larger when large.
    const units = size === "large" ? 1700 : 2100;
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
      if (!tk.loadData(engravable(view.xml))) throw new Error("Verovio could not read this score");
      this.xml = view.xml;
      this.loads++;
      this.selected = "";
    }
    // Verovio counts bars from 1, in document order.
    const select = range ? `${range[0] + 1}-${range[1] + 1}` : "";
    if (select !== this.selected) {
      tk.select(select ? { measureRange: select } : {});
      this.selected = select;
    }
    if (!fresh || select) tk.redoLayout();
    let svg = "";
    for (let p = 1; p <= tk.getPageCount(); p++) svg += tk.renderToSVG(p);
    const pages = document.createElement("div");
    pages.className = `pages ${size}`;
    pages.innerHTML = svg;
    if (size === "large") onePage(pages);
    const layer: Layer = {
      pages,
      key: layerKey(this.loads, size, range),
      width,
      first: range ? range[0] : 0,
      measures: [...pages.querySelectorAll<SVGGElement>("g.measure")],
    };
    this.layers[size] = layer;
    return layer;
  }

  /** Draw the segment, the other hand, the take's results and the bar being
   * played on the layer shown, in place of what it had. */
  private decorate() {
    const pages = this.shown?.pages;
    if (!pages) return;
    pages.querySelectorAll(".band, .now-bar, .wait-cursor").forEach((r) => r.remove());
    pages.querySelectorAll(".other-hand").forEach((g) => g.classList.remove("other-hand"));
    // A take's layer kept from the last take still hides the lines it was
    // not at, and a hidden line has no box to shade (WebKit and Firefox):
    // all are shown to be measured, and arranged again just after.
    pages.querySelectorAll("g.system.off").forEach((g) => g.classList.remove("off"));
    this.shade();
    this.dimOtherHand();
    this.drawMarks();
    this.drawNow(false);
    this.drawExpected();
  }

  /** The bar with this written index, if the layer shown has it. */
  private measure(index: number): SVGGElement | undefined {
    const l = this.shown;
    return l && index >= l.first ? l.measures[index - l.first] : undefined;
  }

  /** The written index of an engraved bar. */
  private measureIndex(m: Element): number {
    const l = this.shown;
    const i = l ? l.measures.indexOf(m as SVGGElement) : -1;
    return i < 0 ? -1 : l!.first + i;
  }

  private shade() {
    const view = this.view!;
    for (const b of view.bars) {
      const m = this.measure(b.measure);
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
    const m = this.now === null ? undefined : this.measure(this.now);
    if (this.large) this.arrange(m);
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
    // While playing, the two lines in view do not move. Only a pane too
    // short for both scrolls, to keep the line being played in it.
    const target = this.large ? (m.closest("g.system") ?? m) : m;
    const s = target.getBoundingClientRect();
    const v = this.el.getBoundingClientRect();
    if (s.top < v.top || s.bottom > v.bottom) target.scrollIntoView({ block: this.large ? "nearest" : "center", behavior: "smooth" });
  }

  /** Show, on a take's layer, the line the bar being played is on and the
   * next one, each in its place: even lines above, odd ones below. When the
   * take moves on to the lower line, the one after it replaces the upper,
   * finished one, and so on: the eye goes down, then back up, and nothing
   * scrolls. With two lines or fewer, they are simply shown. The line is
   * kept once the take ends, so the score stays as it was. */
  private arrange(m: SVGGElement | undefined) {
    const layer = this.shown;
    if (!layer) return;
    const rows = (layer.rows ??= measureRows(layer.pages));
    if (!rows) return;
    if (m) {
      const at = rows.lines.findIndex((l) => l.g.contains(m));
      if (at >= 0) this.line = at;
    }
    // On the last line, the one before it stays where it was.
    const k = Math.max(0, Math.min(this.line, rows.lines.length - 2));
    rows.lines.forEach((l, i) => {
      const on = i === k || i === k + 1;
      l.g.classList.toggle("off", !on);
      const y = i % 2 ? rows.top : rows.bottom - l.height;
      if (on) l.g.setAttribute("transform", `translate(0, ${y - l.y})`);
    });
    rows.svg.setAttribute("height", `${rows.height}px`);
    rows.svg.querySelector(":scope > svg")?.setAttribute("viewBox", rows.viewBox);
  }

  /** In wait mode, light the notes the take waits for (those of them
   * already played less so), with a cursor behind them; no notes clears
   * them. The cursor glides along a line, and the line is the one shown. */
  setExpected(notes: number[], heard: number[] = []) {
    this.expected = notes;
    this.heard = heard;
    this.drawExpected();
  }

  private drawExpected() {
    this.el.querySelectorAll("g.note.n-expected, g.note.n-heard, g.note.n-wait-wrong").forEach((n) => n.classList.remove("n-expected", "n-heard", "n-wait-wrong"));
    const els = this.expected.map((id) => [id, this.noteEl(id)] as const).filter((x): x is readonly [number, SVGGElement] => x[1] !== null);
    for (const [id, el] of els) el.classList.add(this.heard.includes(id) ? "n-heard" : "n-expected");
    let cursor = this.el.querySelector<SVGRectElement>(".wait-cursor");
    const first = els[0]?.[1];
    const system = first?.closest("g.system");
    const measure = first?.closest<SVGGElement>("g.measure");
    if (!first || !system || !measure) {
      cursor?.remove();
      return;
    }
    // Within a line the same cursor moves, so that it glides; on another
    // line it starts afresh.
    if (cursor && cursor.parentNode !== system) {
      cursor.remove();
      cursor = null;
    }
    let x0 = Infinity;
    let x1 = -Infinity;
    for (const [, el] of els) {
      const b = (el.querySelector<SVGGraphicsElement>(".notehead") ?? el).getBBox();
      x0 = Math.min(x0, b.x);
      x1 = Math.max(x1, b.x + b.width);
    }
    const box = staffBox(measure);
    const pad = box.height * 0.12;
    const side = (x1 - x0) * 0.6 + 20;
    if (!cursor) {
      cursor = document.createElementNS(SVG_NS, "rect");
      cursor.setAttribute("class", "wait-cursor");
      system.insertBefore(cursor, system.firstChild);
    }
    cursor.setAttribute("x", String(x0 - side));
    cursor.setAttribute("y", String(box.y - pad));
    cursor.setAttribute("width", String(x1 - x0 + 2 * side));
    cursor.setAttribute("height", String(box.height + 2 * pad));
    cursor.setAttribute("rx", String(side));
  }

  /** A wrong key in wait mode: the notes waited for flash red, briefly,
   * and stay waited for. */
  flashWrong() {
    const lit = [...this.el.querySelectorAll<SVGGElement>("g.note.n-expected, g.note.n-heard, .wait-cursor")];
    for (const el of lit) {
      el.classList.remove("n-wait-wrong");
      // Restart the animation.
      void el.getBoundingClientRect();
      el.classList.add("n-wait-wrong");
    }
    clearTimeout(this.wrongTimer);
    this.wrongTimer = window.setTimeout(() => lit.forEach((el) => el.classList.remove("n-wait-wrong")), 450);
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
    const first = this.view && this.measure(this.view.bars[0]?.measure ?? -1);
    if (!first) return;
    // A take's layer shows its first two lines, cut to them.
    if (this.large) this.el.scrollTop = 0;
    else first.scrollIntoView({ block: "center" });
  }

  private noteEl(noteId: number): SVGGElement | null {
    const id = this.svgIds.get(noteId);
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
      const n = this.noteEl(mark.note);
      if (!n) continue;
      n.classList.add(`n-${mark.status}`);
      const t = document.createElementNS(SVG_NS, "title");
      t.setAttribute("class", "mk");
      t.textContent = mark.title;
      n.prepend(t);
    }
    for (const mk of this.markers) {
      const m = this.measure(mk.measure);
      if (!m) continue;
      const box = m.getBBox();
      const h = Math.max(box.height, 600);
      const x = this.xForBeat(mk.measure, mk.beat, box);
      const g = document.createElementNS(SVG_NS, "g");
      g.setAttribute("class", `mk marker marker-${mk.kind}`);
      g.dataset.finding = String(mk.finding);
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
  flash(target: ScoreTarget) {
    const el = "note" in target ? this.noteEl(target.note) : this.el.querySelector<SVGGElement>(`.marker[data-finding="${target.finding}"]`);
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
      this.shown?.measures.find((g) => {
        const r = g.getBoundingClientRect();
        return e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom;
      }) ??
      null;
    // A click on a note, or close enough to one in the same bar.
    let note = target.closest("g.note");
    if (!note && m) note = nearest(m.querySelectorAll("g.note"), e.clientX, e.clientY, this.reach);
    const noteId = note ? this.noteOfSvg.get(note.id) : undefined;
    const n = noteId !== undefined ? this.notesById.get(noteId) : undefined;
    if (n) {
      this.onSpot({ bar: n.bar, beat: n.beat });
      return;
    }
    if (!m) return;
    const index = this.measureIndex(m);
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
      this.onMark({ finding: Number((hit as SVGGElement).dataset.finding) });
      return;
    }
    const note = this.noteOfSvg.get(hit.id);
    if (note !== undefined) this.onMark({ note });
  }
}

function layerKey(loads: number, size: Size, range: [number, number] | null): string {
  return `${loads}|${size}|${range ? range.join("-") : "all"}`;
}

/** Whether a layer engraved at its width still does for the pane's: a few
 * pixels either way change nothing worth engraving again for. */
function fits(layer: Layer | null | undefined, width: number): boolean {
  return !!layer && Math.abs(Math.max(width, 320) - layer.width) < 24;
}

/** The written bars a take's layer shows: the first to the last of the
 * segment's, in document order. */
function barRange(view: Engraving): [number, number] | null {
  if (!view.bars.length) return null;
  const ms = view.bars.map((b) => b.measure);
  return [Math.min(...ms), Math.max(...ms)];
}

/** Put a take's layer on one page: Verovio starts a new page after so
 * many lines, and the lines are laid out anew during the take anyway. Each
 * page's glyphs are named after it, so they move without a clash. */
function onePage(pages: HTMLDivElement) {
  const [first, ...rest] = pages.querySelectorAll<SVGSVGElement>(":scope > svg");
  const defs = first?.querySelector("defs");
  const margin = first?.querySelector("g.page-margin");
  if (!defs || !margin) return;
  for (const page of rest) {
    defs.append(...(page.querySelector("defs")?.children ?? []));
    margin.append(...page.querySelectorAll("g.system"));
    page.remove();
  }
}

/** Measure the lines of a take's layer and the two places they take turns
 * in. Needs the layer in the pane, laid out as engraved. */
function measureRows(pages: HTMLDivElement): Rows | undefined {
  const svg = pages.querySelector<SVGSVGElement>(":scope > svg");
  const inner = svg?.querySelector<SVGSVGElement>(":scope > svg");
  const margin = inner?.querySelector<SVGGElement>("g.page-margin");
  if (!svg || !inner || !margin || !pages.isConnected) return undefined;
  // A line's box leaves out its own transform, the place it is moved to.
  const boxes = [...margin.querySelectorAll<SVGGElement>(":scope > g.system")].map((g) => ({ g, box: g.getBBox() }));
  if (!boxes.length || !boxes[0].box.height) return undefined;
  const tallest = (parity: number) => Math.max(0, ...boxes.filter((_, i) => i % 2 === parity).map((b) => b.box.height));
  const [a, b] = boxes;
  const above = tallest(0);
  // Between the two places, the gap Verovio leaves between lines.
  const gap = b ? Math.max(b.box.y - (a.box.y + a.box.height), above * 0.08) : 0;
  const start = a.box.y;
  const lower = start + above + gap;
  const end = b ? lower + tallest(1) : start + above;
  // In the page's own units: the page margin moves the lines down, and a
  // little paper is left around them.
  const shift = margin.transform.baseVal.consolidate()?.matrix.f ?? 0;
  const [, , width, height] = (inner.getAttribute("viewBox") ?? "").split(/\s+/).map(Number);
  const pixels = parseFloat(svg.getAttribute("height") ?? "") / height;
  if (!width || !Number.isFinite(pixels)) return undefined;
  const pad = shift / 2;
  const top = shift + start - pad;
  const tall = end - start + 2 * pad;
  return {
    svg,
    lines: boxes.map(({ g, box }) => ({ g, y: box.y, height: box.height })),
    bottom: start + above,
    top: lower,
    viewBox: `0 ${top} ${width} ${tall}`,
    height: Math.round(tall * pixels),
  };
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
