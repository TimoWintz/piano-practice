// The window: pieces and segments on the left, the score in the middle,
// and the practice panel on the right, which walks through one take:
// ready → count-in → recording → your label → the report.

import "@fontsource-variable/nunito";
import "./style.css";
import { backend, type Backend } from "./api";
import { ScoreView } from "./score";
import { RATINGS, SLIP_KINDS, addSlip, describeSlip, hasRepeats, slipAt, type ScoreSpot } from "./label";
import { VirtualPiano, baseFor, codesAt, keyLabels, keyOffset, pitchName, SPAN } from "./keys";
import { PianoView } from "./pianoview";
import { Synth, parseNote } from "./synth";
import { findingHand, findingTarget, findingText, fmtPosition, resultsOnScore, summaryLine, timingLines } from "./report";
import type {
  CaptureEvent,
  ClickSound,
  Library,
  PieceView,
  Ports,
  Rating,
  Saved,
  SegmentView,
  Slip,
  SlipKind,
  TakeResult,
  TakeSummary,
} from "./types";
import { NO_FILTER, SORTS, arrange, isFiltered, levelsOf, loadFilter, tagCounts, tagLabel, type LibraryFilter, type SortKey } from "./catalogue";
import { HAND_ROWS, TEMPO_COLUMNS, groupProgress, groupSegments, handName, handsOf, percentOf, variantAt, type SegmentGroup } from "./variants";

// ---------------------------------------------------------------- helpers

type Child = Node | string | null | undefined | false;
function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  attrs: Record<string, unknown> = {},
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === undefined || v === null || v === false) continue;
    if (k.startsWith("on") && typeof v === "function") el.addEventListener(k.slice(2), v as EventListener);
    else if (k === "class") el.className = String(v);
    else if (v === true) el.setAttribute(k, "");
    else el.setAttribute(k, String(v));
  }
  for (const c of children) if (c !== null && c !== undefined && c !== false) el.append(c);
  return el;
}

function $(id: string): HTMLElement {
  return document.getElementById(id)!;
}

interface Settings {
  cold: boolean;
  countIn: number;
  metronome: boolean;
  click: ClickSound;
  port: string | null;
  clickPort: string | null;
  /** Play on the computer keyboard instead of the piano. */
  keyboard: boolean;
}

const DEFAULTS: Settings = { cold: true, countIn: 1, metronome: false, click: "piano", port: null, clickPort: null, keyboard: false };

function loadSettings(): Settings {
  try {
    return { ...DEFAULTS, ...JSON.parse(localStorage.getItem("settings") ?? "{}") };
  } catch {
    return { ...DEFAULTS };
  }
}

function storageGet(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function saveSettings(s: Settings) {
  try {
    localStorage.setItem("settings", JSON.stringify(s));
  } catch {
    // Settings are a convenience; nothing is lost without them.
  }
}

const GRADE_LABEL: Record<string, string> = { again: "Again", hard: "Hard", good: "Good", easy: "Easy", ungraded: "Ungraded" };

function gradeChip(g: string | null): HTMLElement | null {
  return g ? h("span", { class: `chip grade-${g}` }, GRADE_LABEL[g] ?? g) : null;
}

// ------------------------------------------------------------------ state

type Phase =
  | { kind: "empty" }
  /** A repertoire piece not yet added, and the segment shaded on it. */
  | { kind: "preview"; piece: PieceView; segment: number | null }
  | { kind: "ready" }
  | { kind: "starting" }
  | {
      kind: "recording";
      count: { n: number; i: number; of: number } | null;
      playing: boolean;
      /** The bar the segment is at, by the target tempo: an index into cue.bars. */
      bar: number | null;
      notes: number;
      since: number;
      notices: string[];
    }
  | { kind: "saving"; notices: string[] }
  | { kind: "label"; saved: Saved; rating: Rating | null; slips: Slip[]; slipKind: SlipKind; pass: number; message: string | null }
  | { kind: "report"; result: TakeResult; saved: Saved | null; heldOut: boolean | null };

const state = {
  api: null as unknown as Backend,
  library: null as Library | null,
  /** What the library shows, and in what order; kept between runs. */
  filter: loadFilter(storageGet("libraryView")),
  view: null as SegmentView | null,
  ports: null as Ports | null,
  portsError: null as string | null,
  takes: [] as TakeSummary[],
  tempo: null as number | null,
  settings: loadSettings(),
  phase: { kind: "empty" } as Phase,
  error: null as string | null,
  /** The computer keyboard as a piano, while keyboard mode is on. */
  piano: null as VirtualPiano | null,
  keyLabel: ((c: string) => c) as (code: string) => string,
  /** A take from the computer keyboard is running: notes go to the recorder. */
  keyTake: false,
};

let score: ScoreView;
let pianoView: PianoView;
const synth = new Synth();
let ticker = 0;

function setPhase(p: Phase) {
  state.phase = p;
  if (p.kind !== "starting" && p.kind !== "recording") state.keyTake = false;
  score.picking = p.kind === "label";
  if (p.kind !== "recording") score.setNow(null);
  clearInterval(ticker);
  if (p.kind === "recording") ticker = window.setInterval(renderPanel, 250);
  renderPanel();
}

function fail(e: unknown) {
  state.error = e instanceof Error ? e.message : String(e);
  renderPanel();
}

// ---------------------------------------------------------------- library

function setFilter(change: Partial<LibraryFilter>) {
  state.filter = { ...state.filter, ...change };
  try {
    localStorage.setItem("libraryView", JSON.stringify(state.filter));
  } catch {
    // Like the settings, a convenience.
  }
  syncTools();
  renderPieces();
}

/** The sidebar. The search, level, tag and order controls are made once
 * (the library's tags and levels do not change while the app runs); after
 * that only the list is redrawn, so the search box keeps its focus. */
function renderLibrary() {
  const el = $("library");
  const lib = state.library;
  if (!lib || !document.getElementById("library-list")) {
    el.innerHTML = "";
    el.append(h("h1", {}, "Piano Practice"));
    if (!lib) {
      el.append(h("p", { class: "muted" }, "Loading…"));
      return;
    }
    el.append(libraryTools(lib), h("div", { id: "library-list" }), h("p", { class: "muted small log" }, "Event log: ", lib.db_path));
    syncTools();
  }
  renderPieces();
}

function libraryTools(lib: Library): HTMLElement {
  const f = state.filter;
  const search = h("input", {
    id: "library-search",
    type: "search",
    placeholder: "Search title, composer, tag…",
    "aria-label": "Search pieces",
    value: f.text,
    oninput: (e: Event) => setFilter({ text: (e.target as HTMLInputElement).value }),
    onkeydown: (e: KeyboardEvent) => {
      if (e.key === "Escape" && (e.target as HTMLInputElement).value) {
        (e.target as HTMLInputElement).value = "";
        setFilter({ text: "" });
      }
    },
  });
  const levels = h("div", { class: "level-toggles", role: "group", "aria-label": "Levels" });
  for (const level of levelsOf(lib.pieces)) {
    levels.append(
      h(
        "button",
        {
          class: "level-toggle",
          "data-level": String(level),
          title: `Level ${level}`,
          onclick: () => {
            const on = state.filter.levels.includes(level);
            setFilter({ levels: on ? state.filter.levels.filter((l) => l !== level) : [...state.filter.levels, level].sort() });
          },
        },
        String(level),
      ),
    );
  }
  levels.append(
    h(
      "button",
      { class: "level-toggle", id: "library-added", title: "Only the pieces you have added", onclick: () => setFilter({ addedOnly: !state.filter.addedOnly }) },
      "Added",
    ),
  );
  const tag = h(
    "select",
    { id: "library-tag", "aria-label": "Tag", onchange: (e: Event) => setFilter({ tag: (e.target as HTMLSelectElement).value || null }) },
    h("option", { value: "" }, "Any tag"),
    ...tagCounts(lib.pieces).map(({ tag, count }) => h("option", { value: tag }, `${tagLabel(tag)} (${count})`)),
  );
  const sort = h(
    "select",
    { id: "library-sort", "aria-label": "Order", onchange: (e: Event) => setFilter({ sort: (e.target as HTMLSelectElement).value as SortKey }) },
    ...SORTS.map((o) => h("option", { value: o.key }, o.label)),
  );
  return h(
    "div",
    { class: "library-tools" },
    search,
    h("div", { class: "tools-row" }, h("span", { class: "muted small" }, "Level"), levels),
    h("div", { class: "tools-row" }, tag, sort),
    h("div", { id: "library-count", class: "muted small", "aria-live": "polite" }),
  );
}

/** Show the filter's state on the controls. */
function syncTools() {
  const f = state.filter;
  for (const b of document.querySelectorAll<HTMLButtonElement>(".level-toggle[data-level]")) {
    b.setAttribute("aria-pressed", String(f.levels.includes(Number(b.dataset.level))));
  }
  document.getElementById("library-added")?.setAttribute("aria-pressed", String(f.addedOnly));
  const tag = document.getElementById("library-tag") as HTMLSelectElement | null;
  if (tag) {
    // A saved tag the library no longer has still filters: keep it visible.
    if (f.tag && ![...tag.options].some((o) => o.value === f.tag)) tag.append(h("option", { value: f.tag }, `${tagLabel(f.tag)} (0)`));
    tag.value = f.tag ?? "";
  }
  const sort = document.getElementById("library-sort") as HTMLSelectElement | null;
  if (sort) sort.value = f.sort;
  const search = document.getElementById("library-search") as HTMLInputElement | null;
  if (search && search.value !== f.text) search.value = f.text;
}

function renderPieces() {
  const lib = state.library;
  const el = document.getElementById("library-list");
  if (!lib || !el) return;
  el.innerHTML = "";
  const f = state.filter;
  const shown = arrange(lib.pieces, f);
  const count = document.getElementById("library-count");
  if (count) {
    count.innerHTML = "";
    if (isFiltered(f)) {
      count.append(
        `${shown.length} of ${lib.pieces.length} pieces `,
        h("button", { class: "link", onclick: () => setFilter({ ...NO_FILTER, sort: f.sort }) }, "Show all"),
      );
    }
  }
  if (!shown.length) el.append(h("p", { class: "muted small empty" }, "No piece matches."));
  for (const p of shown) {
    const facts = [p.composer, p.level ? `level ${p.level}` : null, p.bars ? `${p.bars} bars` : null, p.time].filter(Boolean).join(" · ");
    const head = h(
      "div",
      { class: "piece-head" },
      h("div", { class: "piece-title" }, p.title),
      h("div", { class: "muted small" }, facts),
    );
    if (p.tags.length) {
      head.append(
        h(
          "div",
          { class: "tags" },
          ...p.tags.map((t) =>
            h(
              "button",
              {
                class: "tag",
                "aria-pressed": String(f.tag === t),
                title: f.tag === t ? "Show every tag" : `Only pieces tagged ${tagLabel(t)}`,
                onclick: () => setFilter({ tag: f.tag === t ? null : t }),
              },
              tagLabel(t),
            ),
          ),
        ),
      );
    }
    const previewing = state.phase.kind === "preview" && state.phase.piece.piece_id === p.id;
    const piece = h("section", { class: `piece${previewing ? " previewing" : ""}` }, head);
    if (!p.added && p.id) {
      const id = p.id;
      piece.append(
        h(
          "div",
          { class: "piece-actions" },
          h(
            "button",
            {
              class: "ghost small",
              "aria-pressed": String(previewing),
              title: "See the score and its segments before adding it",
              onclick: () => void previewPiece(id),
            },
            "Preview",
          ),
          h("button", { class: "ghost small", onclick: () => void addPiece(id) }, "Add this piece"),
        ),
      );
    }
    const list = h("ul", { class: "segments" });
    for (const g of groupSegments(p.segments)) list.append(segmentGroup(g));
    if (p.segments.length) piece.append(list);
    el.append(piece);
  }
}

function barsLabel(spec: string): string {
  return spec === "all" ? "Whole piece" : `Bars ${spec.replace("-", "–")}`;
}

/** One segment: a row for its bars, and while one of its variants is open,
 * a grid of hands by tempo. */
function segmentGroup(g: SegmentGroup): HTMLElement {
  const current = state.view?.segment_id;
  const open = g.variants.some((v) => v.id === current);
  const progress = groupProgress(g);
  const li = h(
    "li",
    {},
    h(
      "button",
      {
        class: `segment${open ? " selected" : ""}`,
        "aria-expanded": g.variants.length > 1 ? String(open) : null,
        onclick: () => {
          if (!open) void selectSegment(g.base.id);
        },
      },
      h("span", { class: "seg-bars" }, barsLabel(g.base.spec)),
      h("span", { class: "seg-meta" }, progress.takes ? `${progress.takes} take${progress.takes > 1 ? "s" : ""}` : "", gradeChip(progress.last)),
    ),
  );
  if (open && g.variants.length > 1) li.append(variantGrid(g));
  return li;
}

function variantGrid(g: SegmentGroup): HTMLElement {
  const grid = h("div", { class: "variants", role: "group", "aria-label": `Hands and tempo for ${barsLabel(g.base.spec).toLowerCase()}` });
  grid.append(h("span", {}), ...TEMPO_COLUMNS.map((pct) => h("span", { class: "variants-head" }, `${pct}%`)));
  for (const hands of HAND_ROWS) {
    grid.append(h("span", { class: "variants-hand" }, hands === "both" ? "Both" : hands === "right" ? "Right" : "Left"));
    for (const pct of TEMPO_COLUMNS) {
      const v = variantAt(g, hands, pct);
      if (!v) {
        grid.append(h("span", { class: "variant missing", title: `${handName(hands)}: nothing to play in these bars` }));
        continue;
      }
      const selected = v.id === state.view?.segment_id;
      const what = `${handName(hands)} at ${pct}%, ${v.target_bpm} ♩ per minute`;
      const history = v.takes ? `${v.takes} take${v.takes > 1 ? "s" : ""}, last ${GRADE_LABEL[v.last ?? ""] ?? "not graded"}` : "no takes yet";
      grid.append(
        h(
          "button",
          {
            class: `variant${v.last ? ` grade-${v.last}` : ""}${selected ? " selected" : ""}`,
            "aria-current": selected ? "true" : null,
            "aria-label": `${what}; ${history}`,
            title: `${what}\n${history}`,
            onclick: () => void selectSegment(v.id),
          },
          v.takes ? String(v.takes) : "",
        ),
      );
    }
  }
  return grid;
}

/** Show a repertoire piece that is not added yet: its score, and the
 * segments adding it would define. */
async function previewPiece(id: string) {
  const p = state.phase.kind;
  if (p === "starting" || p === "recording" || p === "saving") return;
  if (p === "label" && !confirm("Leave this take without labelling it?")) return;
  const before = state.phase;
  try {
    state.error = null;
    const piece = await state.api.previewPiece(id);
    // Something else was opened while the preview loaded: it stays.
    if (state.phase !== before) return;
    state.view = null;
    state.takes = [];
    setPhase({ kind: "preview", piece, segment: null });
    renderLibrary();
    renderHeading();
    await score.show({ ...piece, bars: [], hands: "both" });
  } catch (e) {
    fail(e);
  }
}

/** Shade one of the previewed piece's segments, or none. */
function previewSegment(index: number | null) {
  const p = state.phase;
  if (p.kind !== "preview") return;
  setPhase({ ...p, segment: index });
  const bars = index === null ? [] : p.piece.segments[index].bars;
  void score.show({ ...p.piece, bars, hands: "both" });
}

/** Add a repertoire piece. From its preview, go on to the segment shaded
 * there (or the first one). */
async function addPiece(id: string) {
  const p = state.phase;
  const from = p.kind === "preview" && p.piece.piece_id === id ? p : null;
  try {
    await state.api.addPiece(id);
    await refreshLibrary();
  } catch (e) {
    fail(e);
    return;
  }
  if (state.phase !== p || !from) return;
  const added = state.library?.pieces.find((x) => x.id === id);
  const spec = from.segment === null ? null : from.piece.segments[from.segment].spec;
  const base = added?.segments.filter((s) => (s.hands ?? "both") === "both" && (s.tempo_percent ?? 100) === 100);
  const next = base?.find((s) => s.spec === spec) ?? base?.[0];
  if (next) await selectSegment(next.id);
  else {
    setPhase({ kind: "empty" });
    renderHeading();
  }
}

async function refreshLibrary() {
  state.library = await state.api.library();
  renderLibrary();
}

async function refreshTakes() {
  state.takes = state.view ? await state.api.takes(state.view.segment_id) : [];
}

async function selectSegment(id: number) {
  const p = state.phase.kind;
  if (p === "starting" || p === "recording" || p === "saving") return;
  if (p === "label" && !confirm("Leave this take without labelling it?")) return;
  try {
    state.error = null;
    state.view = await state.api.segment(id);
    state.tempo = null;
    if (state.piano) {
      // Put the letters where this segment's notes are.
      releaseKeys();
      state.piano.base = baseFor(state.view.cue.range);
    }
    await refreshTakes();
    // The phase first: the sidebar and heading read it (a preview's are
    // drawn differently).
    setPhase({ kind: "ready" });
    renderLibrary();
    renderHeading();
    await score.show(state.view);
  } catch (e) {
    fail(e);
  }
}

function renderHeading() {
  const el = $("heading");
  el.innerHTML = "";
  if (state.phase.kind === "preview") {
    const p = state.phase.piece;
    el.append(
      h("h2", {}, p.title),
      h(
        "div",
        { class: "seg-line" },
        h("span", {}, ["Preview", p.composer, `level ${p.level}`, p.time, `target ${p.tempo} quarter notes per minute`].join(" · ")),
      ),
      h("div", { class: "muted small" }, p.credit),
    );
    return;
  }
  const v = state.view;
  if (!v) return;
  el.append(
    h("h2", {}, v.title),
    h(
      "div",
      { class: "seg-line" },
      h("span", { class: "key" }),
      h(
        "span",
        {},
        [
          v.spec === "all" ? "Whole piece" : capitalize(v.description),
          handsOf(v) === "both" ? (percentOf(v) < 100 ? "Both hands" : null) : handName(handsOf(v)),
          percentOf(v) < 100 ? `${percentOf(v)}% tempo` : null,
          `${v.cue.beats}/${v.cue.beat_type}`,
          `target ${v.target_bpm} quarter notes per minute`,
        ]
          .filter(Boolean)
          .join(" · "),
      ),
    ),
  );
  if (v.credit) el.append(h("div", { class: "muted small" }, v.credit));
}

function capitalize(s: string): string {
  return s.charAt(0).toUpperCase() + s.slice(1);
}

// ------------------------------------------------------------------ panel

function renderPanel() {
  const el = $("panel");
  el.innerHTML = "";
  if (state.error) {
    el.append(
      h("div", { class: "error", role: "alert" }, state.error, h("button", { class: "ghost small", onclick: () => ((state.error = null), renderPanel()) }, "Dismiss")),
    );
  }
  const p = state.phase;
  switch (p.kind) {
    case "empty":
      el.append(h("p", { class: "muted" }, "Pick a segment to practise. Each piece's bars are already split into short phrases. Preview a piece you have not added to see its score first."));
      break;
    case "preview":
      el.append(...previewPanel(p));
      break;
    case "ready":
      el.append(...readyPanel());
      break;
    case "starting":
      el.append(h("div", { class: "big-status" }, "Opening the piano…"));
      break;
    case "recording":
      el.append(...recordingPanel(p));
      break;
    case "saving":
      el.append(h("div", { class: "big-status" }, "Grading…"), ...p.notices.map((n) => h("p", { class: "notice" }, n)));
      break;
    case "label":
      el.append(...labelPanel(p));
      break;
    case "report":
      el.append(...reportPanel(p));
      break;
  }
  syncKeyboard();
}

function previewPanel(p: Extract<Phase, { kind: "preview" }>): Node[] {
  const piece = p.piece;
  const segs = piece.segments;
  return [
    h("p", {}, "Not in your practice yet. Adding it defines these segments, each with hand and tempo variants."),
    h(
      "button",
      { class: "primary wide", onclick: () => void addPiece(piece.piece_id) },
      p.segment === null ? "Add this piece" : `Add this piece and open ${barsLabel(segs[p.segment].spec).toLowerCase()}`,
    ),
    h("h3", {}, "Segments"),
    h(
      "ul",
      { class: "segments preview-segments" },
      ...segs.map((seg, i) =>
        h(
          "li",
          {},
          h(
            "button",
            {
              class: `segment${p.segment === i ? " selected" : ""}`,
              "aria-pressed": String(p.segment === i),
              title: p.segment === i ? "Clear the shading" : `Shade ${seg.description} on the score`,
              onclick: () => previewSegment(p.segment === i ? null : i),
            },
            h("span", { class: "seg-bars" }, barsLabel(seg.spec)),
            h("span", { class: "seg-meta" }, `${seg.notes} notes`),
          ),
        ),
      ),
    ),
    h(
      "div",
      { class: "tags" },
      ...piece.tags.map((t) => h("span", { class: "tag static" }, tagLabel(t))),
    ),
  ];
}

function readyPanel(): Node[] {
  const v = state.view!;
  const s = state.settings;
  const set = (patch: Partial<Settings>) => {
    Object.assign(s, patch);
    saveSettings(s);
    renderPanel();
  };
  const cue = v.cue;
  const out: Node[] = [];
  out.push(
    h(
      "div",
      { class: "card cue" },
      h("div", { class: "label" }, "Starts at"),
      cue.first
        ? h("div", {}, capitalize(cue.first.position), cue.first.after_rest ? " (after a rest)" : "", h("div", { class: "first-notes" }, cue.first.hands.join(" · ")))
        : h("div", {}, "No notes to play"),
    ),
  );
  const tempo = h("input", {
    type: "number",
    min: 20,
    max: 300,
    step: 1,
    value: state.tempo ?? v.target_bpm,
    "aria-label": "Tempo",
    onchange: (e: Event) => {
      const t = Number((e.target as HTMLInputElement).value);
      state.tempo = t > 0 && t !== v.target_bpm ? t : null;
    },
  });
  out.push(
    h(
      "div",
      { class: "controls" },
      h(
        "label",
        { class: "toggle" },
        h("input", { type: "checkbox", checked: s.cold, onchange: (e: Event) => set({ cold: (e.target as HTMLInputElement).checked }) }),
        h("span", {}, "Cold attempt", h("small", {}, "The first unguided play of these bars today; it can count as the day's review.")),
      ),
      h("label", { class: "field" }, h("span", {}, "Tempo"), tempo, h("small", {}, "♩ per minute")),
      h(
        "label",
        { class: "field" },
        h("span", {}, "Count-in"),
        select(
          [
            ["0", "None"],
            ["1", "One bar"],
            ["2", "Two bars"],
          ],
          String(s.countIn),
          (x) => set({ countIn: Number(x) }),
        ),
      ),
    ),
  );
  out.push(
    h(
      "button",
      { class: "record", onclick: () => void startTake(), title: "Space" },
      h("span", { class: "dot" }),
      "Record",
    ),
    h("p", { class: "muted small center" }, "Space starts and stops. The take ends by itself one beat after the last bar, or after 4 s of silence."),
  );
  if (s.keyboard) out.push(h("p", { class: "notice" }, "You will play on the computer keyboard, not the piano (see Piano and clicks)."));
  out.push(settingsDetails(set));
  if (state.takes.length) {
    out.push(
      h("h3", {}, "Earlier takes"),
      h(
        "ul",
        { class: "takes" },
        ...state.takes.slice(0, 8).map((t) =>
          h(
            "li",
            {},
            h(
              "button",
              { class: "take", onclick: () => void openTake(t.id) },
              h("span", {}, `#${t.id}`),
              h("span", { class: "muted" }, `${t.practice_day} · ${t.mode === "cold" ? "cold" : "practice"}${t.cold_review ? " review" : ""}`),
              gradeChip(t.grade),
            ),
          ),
        ),
      ),
    );
  }
  return out;
}

function select(options: [string, string][], value: string, onchange: (v: string) => void): HTMLSelectElement {
  const s = h("select", { onchange: (e: Event) => onchange((e.target as HTMLSelectElement).value) });
  for (const [v, label] of options) s.append(h("option", { value: v, selected: v === value }, label));
  return s;
}

function settingsDetails(set: (p: Partial<Settings>) => void): HTMLElement {
  const s = state.settings;
  const ports = state.ports;
  const d = h("details", { class: "settings" }, h("summary", {}, "Piano and clicks"));
  if (state.portsError) d.append(h("p", { class: "notice" }, state.portsError));
  const inputs: [string, string][] = [["", ports?.inputs.length === 1 ? ports.inputs[0] : "The only input"]];
  for (const n of ports?.inputs ?? []) inputs.push([n, n]);
  const outputs: [string, string][] = [["", s.keyboard ? "This window (no MIDI)" : "Named like the input"]];
  for (const n of ports?.outputs ?? []) outputs.push([n, n]);
  d.open = !!state.portsError || (ports !== null && ports.inputs.length > 1 && !s.port);
  d.append(
    h(
      "label",
      { class: "toggle" },
      h("input", { type: "checkbox", checked: s.keyboard, onchange: (e: Event) => set({ keyboard: (e.target as HTMLInputElement).checked }) }),
      h("span", {}, "Computer keyboard instead of the piano", h("small", {}, "To try things out without MIDI: a piano appears at the bottom, played with the letters on its keys or the mouse. Notes sound in this window; during a take, they and the clicks go to the MIDI output chosen under Clicks to, if any.")),
    ),
    h("label", { class: "field" }, h("span", {}, "MIDI input"), select(inputs, s.port ?? "", (v) => set({ port: v || null }))),
    h(
      "label",
      { class: "field" },
      h("span", {}, "Click sound"),
      select(
        [
          ["piano", "High piano note"],
          ["drums", "Woodblock (drum channel)"],
          ["off", "None: count on screen"],
        ],
        s.click,
        (v) => set({ click: v as ClickSound }),
      ),
    ),
    h("label", { class: "field" }, h("span", {}, "Clicks to"), select(outputs, s.clickPort ?? "", (v) => set({ clickPort: v || null }))),
    h(
      "label",
      { class: "toggle" },
      h("input", { type: "checkbox", checked: s.metronome, onchange: (e: Event) => set({ metronome: (e.target as HTMLInputElement).checked }) }),
      h("span", {}, "Metronome while playing", h("small", {}, "Guidance: such a take is not a cold review.")),
    ),
    h("button", { class: "ghost small", onclick: () => void loadPorts() }, "Look for the piano again"),
  );
  return d;
}

async function loadPorts() {
  try {
    state.ports = await state.api.ports();
    state.portsError = state.ports.inputs.length ? null : "No MIDI input found. Connect the piano over USB.";
  } catch (e) {
    state.ports = null;
    state.portsError = String(e);
  }
  renderPanel();
}

function recordingPanel(p: Extract<Phase, { kind: "recording" }>): Node[] {
  const v = state.view!;
  const out: Node[] = [];
  const counter = h("div", { class: "count", "aria-live": "assertive" });
  if (!p.playing && p.count) {
    const per = v.cue.beats_per_bar;
    const barStart = p.count.i - (p.count.n - 1);
    for (let k = 0; k < per; k++) {
      const i = barStart + k;
      if (i < 0 || i >= p.count.of) continue;
      counter.append(h("span", { class: i === p.count.i ? "beat now" : i < p.count.i ? "beat past" : "beat" }, String(k + 1)));
    }
  } else if (!p.playing) {
    counter.append(h("span", { class: "wait" }, "Get ready"));
  } else if (p.bar !== null && v.cue.bars[p.bar]) {
    const bars = v.cue.bars;
    const b = bars[p.bar];
    const repeated = bars.some((o) => o.measure === b.measure && o.pass !== b.pass);
    counter.append(
      h(
        "div",
        { class: "bar-now" },
        h("span", { class: "bar-label" }, `Bar ${b.bar}`),
        h("span", { class: "bar-of" }, [repeated ? `pass ${b.pass}` : null, `${p.bar + 1} of ${bars.length}`].filter(Boolean).join(" · ")),
        h("span", { class: "bar-track" }, ...bars.map((_, i) => h("span", { class: i === p.bar ? "now" : i < p.bar! ? "past" : "" }))),
      ),
    );
  } else {
    counter.append(h("span", { class: "play" }, "Play"));
  }
  out.push(counter);
  const secs = Math.floor((Date.now() - p.since) / 1000);
  out.push(
    h(
      "div",
      { class: "rec-line" },
      h("span", { class: "rec-dot" }),
      `Recording · ${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, "0")} · ${p.notes} note${p.notes === 1 ? "" : "s"}`,
    ),
    ...p.notices.map((n) => h("p", { class: "notice" }, n)),
    h("button", { class: "stop", onclick: () => void state.api.stopTake(), title: "Space" }, "Stop"),
    h("p", { class: "muted small center" }, "It stops by itself one beat after the last bar, or after 4 s of silence."),
  );
  return out;
}

async function startTake() {
  const v = state.view;
  if (!v || state.phase.kind !== "ready" && state.phase.kind !== "report") return;
  const s = state.settings;
  score.setResults([], []);
  setPhase({ kind: "starting" });
  if (s.keyboard) {
    // Notes held from before the take are not part of it.
    releaseKeys();
    state.keyTake = true;
    // Record (a click or Space) is a gesture, which lets audio start.
    synth.start();
  }
  try {
    await state.api.startTake({
      segment: v.segment_id,
      keyboard: s.keyboard,
      cold: s.cold,
      tempo: state.tempo,
      count_in: s.countIn,
      port: s.port,
      click_port: s.clickPort,
      click: s.click,
      metronome: s.metronome,
      silence: 4,
    });
  } catch (e) {
    setPhase({ kind: "ready" });
    fail(e);
  }
}

function onCaptureEvent(e: CaptureEvent) {
  let p = state.phase;
  if (p.kind === "starting") {
    p = { kind: "recording", count: null, playing: false, bar: null, notes: 0, since: Date.now(), notices: [] };
    setPhase(p);
  }
  if (p.kind !== "recording") return;
  if (state.keyTake && windowSound() && state.settings.click !== "off") {
    if (e.event === "count" || e.event === "tick") synth.click(e.n === 1);
    // The beat after the count-in: a bar's first beat if the count filled whole bars.
    else if (e.event === "play") synth.click((p.count?.of ?? 0) % state.view!.cue.beats_per_bar === 0);
  }
  switch (e.event) {
    case "count":
      p.count = { n: e.n, i: e.i, of: e.of };
      break;
    case "play":
    case "ready":
      p.playing = true;
      break;
    case "bar":
      p.playing = true;
      p.bar = e.index;
      score.setNow(e.measure);
      break;
    case "note":
      p.notes = e.count;
      break;
    case "no_click_output":
      p.notices.push(`No clicks: ${e.reason}. Count on screen.`);
      break;
    case "echoes_removed":
      p.notices.push(`${e.count} clicks echoed back by the piano were left out.`);
      break;
    case "capture_failed":
      p.notices.push(`Capture failed: ${e.reason}`);
      break;
    default:
      return;
  }
  renderPanel();
}

function onSaved(s: Saved) {
  if (s.graded) {
    setPhase({ kind: "label", saved: s, rating: null, slips: [], slipKind: "pitch", pass: 1, message: null });
  } else {
    void showReport(s.take_id, s, null);
  }
}

// ------------------------------------------------------------------ label

function labelPanel(p: Extract<Phase, { kind: "label" }>): Node[] {
  const v = state.view!;
  const out: Node[] = [];
  out.push(h("h3", {}, "How did that go?"), h("p", { class: "muted small" }, "Your own judgement, before you see the evaluator's. It is how the grading is checked."));
  out.push(
    h(
      "div",
      { class: "ratings", role: "radiogroup", "aria-label": "Your grade" },
      ...RATINGS.map((r) =>
        h(
          "button",
          {
            class: `rating grade-${r.rating}${p.rating === r.rating ? " chosen" : ""}`,
            role: "radio",
            "aria-checked": p.rating === r.rating ? "true" : "false",
            onclick: () => ((p.rating = r.rating), renderPanel()),
          },
          h("strong", {}, r.label),
          h("small", {}, r.hint),
        ),
      ),
    ),
  );
  out.push(
    h("h3", {}, "Slips you noticed"),
    h("p", { class: "muted small" }, "Choose what happened, then click the note (or the bar) on the score."),
    h(
      "div",
      { class: "kinds" },
      ...SLIP_KINDS.map((k) =>
        h(
          "button",
          { class: `kind${p.slipKind === k.kind ? " chosen" : ""}`, title: k.hint || null, onclick: () => ((p.slipKind = k.kind), renderPanel()) },
          k.label,
        ),
      ),
    ),
  );
  if (hasRepeats(v)) {
    out.push(
      h(
        "div",
        { class: "passes" },
        h("span", { class: "muted small" }, "In repeated bars, on pass"),
        ...[1, 2].map((n) => h("button", { class: `kind${p.pass === n ? " chosen" : ""}`, onclick: () => ((p.pass = n), renderPanel()) }, String(n))),
      ),
    );
  }
  if (p.message) out.push(h("p", { class: "notice" }, p.message));
  out.push(
    p.slips.length
      ? h(
          "ul",
          { class: "slips" },
          ...p.slips.map((s, i) =>
            h(
              "li",
              {},
              describeSlip(s),
              h("button", { class: "ghost small", "aria-label": `Remove ${describeSlip(s)}`, onclick: () => ((p.slips = p.slips.filter((_, j) => j !== i)), renderPanel()) }, "×"),
            ),
          ),
        )
      : h("p", { class: "muted small" }, "None noted yet; a clean take needs none."),
  );
  out.push(
    h(
      "div",
      { class: "row" },
      h("button", { class: "primary", disabled: !p.rating, onclick: () => void submitLabel(p) }, "Save and see the report"),
      h("button", { class: "ghost", onclick: () => void showReport(p.saved.take_id, p.saved, null) }, "Skip"),
    ),
  );
  return out;
}

function onSpot(spot: ScoreSpot) {
  const p = state.phase;
  if (p.kind !== "label" || !state.view) return;
  const s = slipAt(state.view, spot, p.slipKind, p.pass);
  if (typeof s === "string") p.message = s;
  else {
    p.message = null;
    p.slips = addSlip(p.slips, s);
  }
  renderPanel();
}

async function submitLabel(p: Extract<Phase, { kind: "label" }>) {
  if (!p.rating) return;
  try {
    const held = await state.api.saveLabel(p.saved.take_id, p.rating, p.slips);
    await showReport(p.saved.take_id, p.saved, held);
  } catch (e) {
    fail(e);
  }
}

// ----------------------------------------------------------------- report

async function openTake(id: number) {
  await showReport(id, null, null);
}

async function showReport(takeId: number, saved: Saved | null, heldOut: boolean | null) {
  try {
    const result = await state.api.takeResult(takeId);
    if (state.view && result.take.segment_id !== state.view.segment_id) {
      await selectSegment(result.take.segment_id);
    }
    const { marks, markers } = resultsOnScore(state.view!, result.evaluation);
    score.setResults(marks, markers);
    setPhase({ kind: "report", result, saved, heldOut });
    await refreshTakes();
    await refreshLibrary();
  } catch (e) {
    fail(e);
  }
}

function reportPanel(p: Extract<Phase, { kind: "report" }>): Node[] {
  const r = p.result;
  const e = r.evaluation;
  const out: Node[] = [];
  const grade = e.outcome.status === "graded" ? e.outcome.rating : "ungraded";
  out.push(
    h(
      "div",
      { class: `verdict grade-${grade}` },
      h("div", { class: "verdict-grade" }, GRADE_LABEL[grade]),
      h("div", { class: "verdict-why" }, e.outcome.status === "graded" ? e.outcome.reasons.join("; ") : e.outcome.reason),
    ),
    h("p", { class: "muted small" }, `Take ${r.take.id} · ${r.take.practice_day} · ${r.take.mode === "cold" ? "cold attempt" : "practice"}`),
  );
  if (r.take.mode === "cold") {
    out.push(
      h(
        "p",
        { class: "small" },
        r.take.cold_review
          ? p.saved
            ? "This counts as today's cold review."
            : `This was the cold review of ${r.take.practice_day}.`
          : `Not a cold review${p.saved?.cold_note ? `: ${p.saved.cold_note}` : ""}.`,
      ),
    );
  }
  if (r.label) {
    const agree = r.label.rating === grade;
    out.push(
      h(
        "p",
        { class: "small" },
        `You said ${GRADE_LABEL[r.label.rating]}${agree ? ", and so does the evaluator." : "."}`,
        p.heldOut ? " This take is held out for the final check." : "",
      ),
    );
  }
  out.push(h("p", {}, summaryLine(e)));
  const pitch = e.findings.map((f, i) => [f, i] as const).filter(([f]) => ["wrong_note", "missed_note", "extra_note"].includes(f.kind));
  const flow = e.findings.map((f, i) => [f, i] as const).filter(([f]) => ["hesitation", "stop", "restart"].includes(f.kind));
  for (const [title, list] of [
    ["Notes", pitch],
    ["Flow", flow],
  ] as const) {
    if (!list.length) continue;
    out.push(
      h("h3", {}, title),
      h(
        "ul",
        { class: "findings" },
        ...list.map(([f, i]) =>
          h(
            "li",
            {},
            h(
              "button",
              { class: `finding finding-${f.kind}`, onclick: () => score.flash(findingTarget(f, i)) },
              h("span", { class: "where" }, `${f.kind === "extra_note" ? "near " : ""}${fmtPosition(f.position)}`, findingHand(f) ? ` · ${findingHand(f)}` : ""),
              h("span", {}, findingText(f)),
            ),
          ),
        ),
      ),
    );
  }
  out.push(h("h3", {}, "Timing"), h("ul", { class: "plain" }, ...timingLines(e).map((t) => h("li", {}, t))));
  out.push(h("details", { class: "full" }, h("summary", {}, "Full report"), h("pre", {}, r.report)));
  out.push(
    h(
      "div",
      { class: "row" },
      h("button", { class: "record", onclick: () => void startTake(), title: "Space" }, h("span", { class: "dot" }), "Record again"),
      h("button", { class: "ghost", onclick: () => (score.setResults([], []), setPhase({ kind: "ready" })) }, "Done"),
    ),
  );
  return out;
}

// ------------------------------------------------------------------- start

/** The keys of the computer keyboard in keyboard mode; true if one was used. */
function onPianoKey(e: KeyboardEvent, down: boolean): boolean {
  const piano = state.piano;
  if (!piano || e.ctrlKey || e.metaKey || e.altKey) return false;
  if ((e.target as HTMLElement).closest?.("input, select, textarea")) return false;
  if (down && (e.code === "ArrowLeft" || e.code === "ArrowRight")) {
    e.preventDefault();
    if (piano.shift(e.code === "ArrowRight" ? 1 : -1)) syncKeyboard();
    return true;
  }
  if (keyOffset(e.code) === null) return false;
  e.preventDefault();
  // The first key pressed is the gesture that lets the window make sound.
  if (down) synth.start();
  const msg = down ? (e.repeat ? null : piano.down(e.code)) : piano.up(e.code);
  if (msg) playNote(msg);
  return true;
}

/** The window sounds the notes, unless a take sends them to a MIDI output. */
function windowSound(): boolean {
  return !(state.keyTake && state.settings.clickPort);
}

/** A note from the computer keyboard or the mouse: heard, shown, and recorded during a take. */
function playNote(msg: number[]) {
  const n = parseNote(msg);
  if (n) pianoView.setDown(n.pitch, n.on);
  if (windowSound()) synth.midi(msg);
  if (state.keyTake) void state.api.playKey(msg);
}

function releaseKeys() {
  for (const m of state.piano?.releaseAll() ?? []) playNote(m);
}

/** Show or hide the piano at the bottom, with the letters on the keys they play. */
function syncKeyboard() {
  if (!pianoView) return;
  const on = state.settings.keyboard;
  $("keyboard").hidden = !on;
  if (!on) {
    releaseKeys();
    state.piano = null;
    return;
  }
  const piano = (state.piano ??= new VirtualPiano(state.view?.cue.range));
  pianoView.setLabels((p) => codesAt(p - piano.base).map(state.keyLabel));
  $("keyboard-range").textContent = `Computer keyboard: ${pitchName(piano.base)} to ${pitchName(piano.base + SPAN)}${state.keyTake ? " · recording" : ""}`;
}

function onKey(e: KeyboardEvent) {
  if (onPianoKey(e, true)) return;
  if (e.code !== "Space" || e.repeat) return;
  const t = e.target as HTMLElement;
  if (t.closest("input, select, textarea, button, summary")) return;
  const p = state.phase.kind;
  if (p === "ready" || p === "report") {
    e.preventDefault();
    void startTake();
  } else if (p === "recording" || p === "starting") {
    e.preventDefault();
    void state.api.stopTake();
  }
}

async function main() {
  score = new ScoreView($("score"));
  score.onSpot = onSpot;
  try {
    state.api = await backend();
  } catch (e) {
    $("panel").textContent = String(e);
    return;
  }
  await state.api.onTake({
    event: onCaptureEvent,
    saved: (s) => {
      if (state.phase.kind === "starting" || state.phase.kind === "recording") setPhase({ kind: "saving", notices: state.phase.kind === "recording" ? state.phase.notices : [] });
      onSaved(s);
    },
    error: (m) => {
      setPhase({ kind: "ready" });
      fail(m);
    },
  });
  pianoView = new PianoView($("keyboard"), {
    down: (p) => {
      synth.start();
      playNote([0x90, p, 80]);
    },
    up: (p) => playNote([0x80, p, 0]),
  });
  document.addEventListener("keydown", onKey);
  document.addEventListener("keyup", (e) => void onPianoKey(e, false));
  window.addEventListener("blur", releaseKeys);
  void keyLabels().then((l) => {
    state.keyLabel = l;
    syncKeyboard();
  });
  renderLibrary();
  renderPanel();
  void loadPorts();
  try {
    await refreshLibrary();
  } catch (e) {
    fail(e);
  }
}

void main();
