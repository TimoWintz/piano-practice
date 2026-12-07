// The window has two screens. The pieces: find one, and open it (or preview
// one not added yet). One piece's practice: its segments as tabs above the
// score, and a panel beside it that walks through one take:
// ready → count-in → recording → the report, where the player can correct
// the grade or the findings (and otherwise agrees with them).
// During a take the score fills the window, engraved large, under a strip
// with the count and Stop. The piano and its sounds are set in a sheet of
// their own (Settings), out of the way.

import "@fontsource-variable/nunito";
import "./style.css";
import { backend, type Backend } from "./api";
import { ScoreView } from "./score";
import { RATINGS, SLIP_KINDS, addSlip, describeSlip, hasRepeats, slipAt, type ScoreSpot } from "./label";
import { VirtualPiano, baseFor, codesAt, keyLabels, keyOffset, pitchName, SPAN } from "./keys";
import { PianoView } from "./pianoview";
import { Synth, parseNote } from "./synth";
import { detailLines, findingHand, findingTarget, findingText, fmtPosition, resultsOnScore, summaryLine, tempoLines, tempoView } from "./report";
import { offText, tempoChart } from "./tempochart";
import type {
  CaptureEvent,
  ClickSound,
  Evaluation,
  Hands,
  Library,
  LibraryPiece,
  PieceView,
  Ports,
  Profiles,
  Rating,
  Review,
  Saved,
  SegmentView,
  Slip,
  SlipKind,
  TakeResult,
  TakeSummary,
} from "./types";
import { NO_FILTER, SORTS, arrange, isFiltered, levelsOf, loadFilter, tagCounts, tagLabel, type LibraryFilter } from "./catalogue";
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

function storageSet(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Settings and the like are a convenience; nothing is lost without them.
  }
}

const GRADE_LABEL: Record<string, string> = { again: "Again", hard: "Hard", good: "Good", easy: "Easy", ungraded: "Ungraded" };

function gradeChip(g: string | null): HTMLElement | null {
  return g ? h("span", { class: `chip grade-${g}` }, GRADE_LABEL[g] ?? g) : null;
}

/** A small dot in a grade's colour, or nothing. */
function gradeDot(g: string | null): HTMLElement | null {
  return g ? h("span", { class: `dot-grade grade-${g}`, title: `Last: ${GRADE_LABEL[g] ?? g}` }) : null;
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
      /** The bar the player is at (by the target tempo with the metronome): an index into cue.bars. */
      bar: number | null;
      notes: number;
      since: number;
      notices: string[];
    }
  | { kind: "saving"; notices: string[] }
  | { kind: "report"; result: TakeResult; saved: Saved | null; review: ReviewState | null };

/** The player's corrections of a graded take's report, saved as they are made. */
interface ReviewState {
  /** The grade the player gives, if not the evaluator's. */
  rating: Rating | null;
  disputed: number[];
  missed: Slip[];
  /** Null until the take has a review. */
  heldOut: boolean | null;
  gradeOpen: boolean;
  /** Whether taps on the score add missed slips. */
  picking: boolean;
  slipKind: SlipKind;
  pass: number;
  message: string | null;
  /** A save is on its way, and whether another must follow it. */
  saving: boolean;
  again: boolean;
}

type Screen = "library" | "practice";

const state = {
  api: null as unknown as Backend,
  library: null as Library | null,
  /** What the library shows, and in what order; kept between runs. */
  filter: loadFilter(storageGet("libraryView")),
  /** The library's level, tag and order controls are shown. */
  filtersOpen: false,
  screen: "library" as Screen,
  view: null as SegmentView | null,
  ports: null as Ports | null,
  portsError: null as string | null,
  /** The Settings sheet is open. */
  settingsShown: false,
  /** The players on this computer, and the one whose pieces are shown. */
  profiles: null as Profiles | null,
  /** The Profiles sheet is open. */
  profilesShown: false,
  /** A name being typed in the Profiles sheet: for a new profile, or the open one's. */
  profileEdit: null as { mode: "new" | "rename"; name: string } | null,
  /** A change to the profiles is on its way: nothing else can start until it is done. */
  profileBusy: false,
  /** Why the last change in the Profiles sheet did not go through. */
  profileMessage: null as string | null,
  /** "Take options" as last opened or closed, kept while the panel is redrawn. */
  optionsOpen: false,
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

/** A take is under way: the window shows the score and the take, nothing else. */
function isFocus(p: Phase): boolean {
  return p.kind === "starting" || p.kind === "recording" || p.kind === "saving";
}

function setPhase(p: Phase) {
  state.phase = p;
  if (p.kind !== "starting" && p.kind !== "recording") state.keyTake = false;
  if (p.kind !== "recording") score.setNow(null);
  clearInterval(ticker);
  if (p.kind === "recording") ticker = window.setInterval(renderPanel, 250);
  const focus = isFocus(p);
  $("app").classList.toggle("focus", focus);
  void score.setLarge(focus);
  renderPanel();
}

function setScreen(s: Screen) {
  state.screen = s;
  $("app").dataset.screen = s;
  if (s === "library") renderLibrary();
  else renderTopbar();
}

function fail(e: unknown) {
  state.error = e instanceof Error ? e.message : String(e);
  renderError();
}

function renderError() {
  const el = $("error");
  el.hidden = !state.error;
  el.innerHTML = "";
  if (state.error) {
    el.append(h("span", {}, state.error), h("button", { class: "ghost", onclick: () => ((state.error = null), renderError()) }, "Dismiss"));
  }
}

/** The gear that opens Settings, on both screens. */
function settingsButton(): HTMLElement {
  return h("button", { class: "ghost settings-open", "aria-label": "Settings", title: "Piano, clicks and sound", onclick: () => openSettings() }, "⚙", h("span", {}, "Settings"));
}

// ---------------------------------------------------------------- library

function setFilter(change: Partial<LibraryFilter>) {
  state.filter = { ...state.filter, ...change };
  storageSet("libraryView", state.filter);
  syncTools();
  renderPieces();
}

/** The pieces screen. The search, level, tag and order controls are made
 * once (the library's tags and levels do not change while the app runs);
 * after that only the list is redrawn, so the search box keeps its focus. */
function renderLibrary() {
  const el = $("library");
  const lib = state.library;
  if (!lib || !document.getElementById("library-list")) {
    el.innerHTML = "";
    el.append(h("div", { class: "library-head" }, h("h1", {}, "Piano Practice"), h("span", { id: "library-back" }), h("span", { id: "library-profile" }), settingsButton()));
    if (!lib) {
      el.append(h("p", { class: "muted" }, "Loading…"));
      return;
    }
    el.append(libraryTools(lib), h("div", { id: "library-list" }));
    syncTools();
  }
  renderBack();
  renderProfileButton();
  renderPieces();
}

/** On the pieces screen, the way back to the piece that is open. */
function renderBack() {
  const el = document.getElementById("library-back");
  if (!el) return;
  el.innerHTML = "";
  const title = state.phase.kind === "preview" ? state.phase.piece.title : state.view?.title;
  if (title) el.append(h("button", { class: "primary back-to", onclick: () => setScreen("practice") }, `Back to ${title} ›`));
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
      if (e.key === "Escape" && (e.target as HTMLInputElement).value) setFilter({ text: "" });
    },
  });
  // Escape needs a keyboard: a button clears the search too.
  const clear = h("button", { id: "library-search-clear", class: "search-clear", "aria-label": "Clear the search", onclick: () => setFilter({ text: "" }) }, "×");
  const toggle = h(
    "button",
    {
      id: "library-filters-toggle",
      class: "ghost filters-toggle",
      "aria-controls": "library-filters",
      onclick: () => {
        state.filtersOpen = !state.filtersOpen;
        syncTools();
      },
    },
    "Filters",
    h("span", { id: "library-filters-count", class: "badge" }),
  );
  const levels = h("div", { class: "chips", role: "group", "aria-label": "Levels" });
  for (const level of levelsOf(lib.pieces)) {
    levels.append(
      h(
        "button",
        {
          class: "chip-toggle level-toggle",
          "data-level": String(level),
          "aria-label": `Level ${level}`,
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
    h("button", { class: "chip-toggle", id: "library-added", onclick: () => setFilter({ addedOnly: !state.filter.addedOnly }) }, "Added only"),
  );
  return h(
    "div",
    { class: "library-tools" },
    h("div", { class: "search-row" }, h("div", { class: "search-box" }, search, clear), toggle),
    h(
      "div",
      { id: "library-filters", class: "filters" },
      h("div", { class: "filter-group" }, h("div", { class: "tools-label muted small" }, "Level"), levels),
      h(
        "div",
        { class: "filter-group" },
        h("div", { class: "tools-label muted small" }, "Tag"),
        h("div", { id: "library-tags", class: "chips", role: "group", "aria-label": "Tag" }, ...tagCounts(lib.pieces).map(({ tag, count }) => tagToggle(tag, count))),
      ),
      h(
        "div",
        { class: "filter-group" },
        h("div", { class: "tools-label muted small" }, "Order"),
        h(
          "div",
          { id: "library-sort", class: "chips", role: "radiogroup", "aria-label": "Order" },
          ...SORTS.map((o) =>
            h("button", { class: "chip-toggle", role: "radio", "data-sort": o.key, onclick: () => setFilter({ sort: o.key }) }, o.label),
          ),
        ),
      ),
    ),
    h("div", { id: "library-count", class: "muted small", "aria-live": "polite" }),
  );
}

function tagToggle(tag: string, count: number): HTMLElement {
  return h(
    "button",
    {
      class: "chip-toggle tag-toggle",
      "data-tag": tag,
      "aria-label": `${tagLabel(tag)}, ${count} piece${count === 1 ? "" : "s"}`,
      onclick: () => setFilter({ tag: state.filter.tag === tag ? null : tag }),
    },
    tagLabel(tag),
    h("span", { class: "tag-count" }, String(count)),
  );
}

/** How many of the level, tag and "added" filters are on. */
function filtersOn(f: LibraryFilter): number {
  return f.levels.length + (f.tag ? 1 : 0) + (f.addedOnly ? 1 : 0);
}

/** Show the filter's state on the controls. */
function syncTools() {
  const f = state.filter;
  for (const b of document.querySelectorAll<HTMLButtonElement>(".level-toggle[data-level]")) {
    b.setAttribute("aria-pressed", String(f.levels.includes(Number(b.dataset.level))));
  }
  document.getElementById("library-added")?.setAttribute("aria-pressed", String(f.addedOnly));
  const tags = document.getElementById("library-tags");
  // A saved tag the library no longer has still filters: keep it visible.
  if (tags && f.tag && !tags.querySelector(`[data-tag="${CSS.escape(f.tag)}"]`)) tags.append(tagToggle(f.tag, 0));
  for (const b of document.querySelectorAll<HTMLButtonElement>("#library-tags [data-tag]")) {
    b.setAttribute("aria-pressed", String(b.dataset.tag === f.tag));
  }
  for (const b of document.querySelectorAll<HTMLButtonElement>("#library-sort [data-sort]")) {
    b.setAttribute("aria-checked", String(b.dataset.sort === f.sort));
  }
  const search = document.getElementById("library-search") as HTMLInputElement | null;
  if (search && search.value !== f.text) search.value = f.text;
  const clear = document.getElementById("library-search-clear");
  if (clear) clear.hidden = !f.text;
  const filters = document.getElementById("library-filters");
  if (filters) filters.hidden = !state.filtersOpen;
  document.getElementById("library-filters-toggle")?.setAttribute("aria-expanded", String(state.filtersOpen));
  const n = filtersOn(f);
  const badge = document.getElementById("library-filters-count");
  if (badge) {
    badge.textContent = n ? String(n) : "";
    badge.hidden = !n;
  }
}

/** Takes on all of a piece's segments, and the grade of the latest. */
function pieceProgress(p: LibraryPiece): { takes: number; last: string | null } {
  let takes = 0;
  let last: string | null = null;
  let latest = -1;
  for (const s of p.segments) {
    takes += s.takes;
    if (s.last_take != null && s.last_take > latest) {
      latest = s.last_take;
      last = s.last;
    }
  }
  return { takes, last };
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
        h("span", {}, `${shown.length} of ${lib.pieces.length} pieces`),
        h("button", { class: "ghost", onclick: () => setFilter({ ...NO_FILTER, sort: f.sort }) }, "Show all"),
      );
    }
  }
  if (!shown.length) el.append(h("p", { class: "muted small empty" }, "No piece matches."));
  const ph = state.phase;
  const current = ph.kind === "preview" ? null : currentPiece();
  for (const p of shown) {
    const open = ph.kind === "preview" ? p.id === ph.piece.piece_id : p === current;
    const facts = [p.composer, p.level ? `level ${p.level}` : null, p.bars ? `${p.bars} bars` : null, p.time].filter(Boolean).join(" · ");
    const progress = pieceProgress(p);
    const groups = groupSegments(p.segments).length;
    const status = p.added && !groups
      ? h("span", { class: "piece-status small" }, "No segments yet: add some with piano segment add")
      : p.added
      ? h(
          "span",
          { class: "piece-status small" },
          progress.takes ? `${progress.takes} take${progress.takes > 1 ? "s" : ""}` : `${groups} segment${groups === 1 ? "" : "s"}`,
          gradeChip(progress.last),
        )
      : h("span", { class: "piece-status piece-hint small" }, "Not added yet · Preview ›");
    // An added piece opens; one not added yet is previewed, and added from there.
    const id = p.id;
    el.append(
      h(
        "button",
        {
          class: `piece${p.added ? "" : " previewable"}${open ? " open" : ""}`,
          "aria-label": p.added ? `Open ${p.title}` : `Preview ${p.title}`,
          // Nothing to practise in it yet.
          disabled: p.added && !groups,
          onclick: () => void (p.added || !id ? openPiece(p) : previewPiece(id)),
        },
        h("span", { class: "piece-title" }, p.title),
        h("span", { class: "muted small" }, facts),
        p.tags.length ? h("span", { class: "tags" }, ...p.tags.map((t) => h("span", { class: "tag static" }, tagLabel(t)))) : null,
        status,
      ),
    );
  }
}

function barsLabel(spec: string): string {
  return spec === "all" ? "Whole piece" : `Bars ${spec.replace("-", "–")}`;
}

/** A piece's name in the record of the segment last opened in it. */
function pieceKey(p: LibraryPiece): string {
  return p.id ?? p.title;
}

/** Where the segment last opened in each piece is kept: segment ids are
 * those of the open profile's log. */
function lastSegmentsKey(): string {
  const id = state.profiles?.current;
  if (id === "default") return "lastSegments";
  if (id) return `lastSegments:${id}`;
  // PIANO_DB names the log (or the profiles could not be read).
  return `lastSegments:db:${state.library?.db_path ?? ""}`;
}

function lastSegments(): Record<string, number> {
  try {
    return JSON.parse(storageGet(lastSegmentsKey()) ?? "{}");
  } catch {
    return {};
  }
}

/** Open an added piece at the segment last opened in it, or its first. */
async function openPiece(p: LibraryPiece) {
  if (state.phase.kind !== "preview" && state.view && p.segments.some((s) => s.id === state.view!.segment_id)) {
    setScreen("practice");
    return;
  }
  const groups = groupSegments(p.segments);
  if (!groups.length) return;
  const remembered = lastSegments()[pieceKey(p)];
  await selectSegment(p.segments.some((s) => s.id === remembered) ? remembered : groups[0].base.id);
}

/** The library's piece the open segment belongs to. */
function currentPiece(): LibraryPiece | undefined {
  const id = state.view?.segment_id;
  return id === undefined ? undefined : state.library?.pieces.find((p) => p.segments.some((s) => s.id === id));
}

/** The open segment's bars, with all their hand and tempo variants. */
function currentGroup(): SegmentGroup | undefined {
  const id = state.view?.segment_id;
  const p = currentPiece();
  return p && groupSegments(p.segments).find((g) => g.variants.some((v) => v.id === id));
}

/** Counts segment/preview/report/profile navigations so an older async load
 * cannot overwrite a newer selection. */
let navGen = 0;

/** Show a repertoire piece that is not added yet: its score, and the
 * segments adding it would define. */
async function previewPiece(id: string) {
  const p = state.phase.kind;
  if (p === "starting" || p === "recording" || p === "saving") return;
  const gen = ++navGen;
  try {
    state.error = null;
    renderError();
    const piece = await state.api.previewPiece(id);
    // Something else was opened while the preview loaded: it stays.
    if (gen !== navGen) return;
    state.view = null;
    state.takes = [];
    setPhase({ kind: "preview", piece, segment: null });
    // The score pane must be shown before it is engraved, to know its width.
    setScreen("practice");
    await score.show({ ...piece, bars: [], hands: "both" });
  } catch (e) {
    if (gen === navGen) fail(e);
  }
}

/** Shade one of the previewed piece's segments, or none. */
function previewSegment(index: number | null) {
  const p = state.phase;
  if (p.kind !== "preview") return;
  setPhase({ ...p, segment: index });
  renderTopbar();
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
    setScreen("library");
  }
}

async function refreshLibrary() {
  state.library = await state.api.library();
  renderLibrary();
  if (state.screen === "practice") renderTopbar();
}

/** Reload the takes of the segment shown, unless another navigation began meanwhile. */
async function refreshTakes(gen = navGen) {
  const takes = state.view ? await state.api.takes(state.view.segment_id) : [];
  if (gen === navGen) state.takes = takes;
}

async function selectSegment(id: number): Promise<boolean> {
  const p = state.phase.kind;
  if (p === "starting" || p === "recording" || p === "saving") return false;
  const gen = ++navGen;
  try {
    state.error = null;
    renderError();
    const view = await state.api.segment(id);
    if (gen !== navGen) return false;
    state.view = view;
    state.tempo = null;
    if (state.piano) {
      // Put the letters where this segment's notes are.
      releaseKeys();
      state.piano.base = baseFor(state.view.cue.range);
    }
    const piece = currentPiece();
    if (piece) storageSet(lastSegmentsKey(), { ...lastSegments(), [pieceKey(piece)]: id });
    await refreshTakes(gen);
    if (gen !== navGen) return false;
    // The phase first: the top bar reads it (a preview's is drawn differently).
    setPhase({ kind: "ready" });
    setScreen("practice");
    await score.show(state.view);
    return gen === navGen;
  } catch (e) {
    if (gen === navGen) fail(e);
    return false;
  }
}

/** Above the score: the way back to the pieces, the piece and segment, the
 * segments as tabs, and Settings. */
function renderTopbar() {
  const el = $("topbar");
  el.innerHTML = "";
  const back = h("button", { class: "ghost back", onclick: () => setScreen("library") }, "‹ Pieces");
  let title = "";
  let line: string[] = [];
  let tabs: HTMLElement[] = [];
  const ph = state.phase;
  if (ph.kind === "preview") {
    const p = ph.piece;
    title = p.title;
    line = ["Preview", p.composer, `level ${p.level}`, p.time, `${p.tempo} bpm`];
    tabs = p.segments.map((seg, i) =>
      h(
        "button",
        {
          class: "tab",
          "aria-pressed": String(ph.segment === i),
          title: ph.segment === i ? "Clear the shading" : `Shade ${seg.description} on the score`,
          onclick: () => previewSegment(ph.segment === i ? null : i),
        },
        barsLabel(seg.spec),
      ),
    );
  } else {
    const v = state.view;
    if (!v) return;
    title = v.title;
    const hands = handsOf(v);
    const pct = percentOf(v);
    line = [
      v.spec === "all" ? "Whole piece" : capitalize(v.description),
      hands === "both" ? (pct < 100 ? "Both hands" : "") : handName(hands),
      pct < 100 ? `${pct}% tempo` : "",
      `${v.cue.beats}/${v.cue.beat_type}`,
      `target ${v.target_bpm} bpm`,
    ].filter(Boolean);
    const piece = currentPiece();
    const open = currentGroup();
    tabs = piece
      ? groupSegments(piece.segments).map((g) =>
          h(
            "button",
            {
              class: "tab",
              "aria-pressed": String(g.key === open?.key),
              // The same hands and tempo in other bars, where there are such.
              onclick: () => g.key !== open?.key && void selectSegment((variantAt(g, hands, pct) ?? g.base).id),
            },
            barsLabel(g.base.spec),
            gradeDot(groupProgress(g).last),
          ),
        )
      : [];
  }
  el.append(
    h("div", { class: "topbar-row" }, back, h("div", { class: "titles" }, h("h2", {}, title), h("div", { class: "seg-line" }, line.join(" · "))), settingsButton()),
  );
  if (tabs.length > 1 || ph.kind === "preview") {
    const row = h("div", { class: "tabs", role: "group", "aria-label": "Segments" }, ...tabs);
    el.append(row);
    row.querySelector('[aria-pressed="true"]')?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }
}

function capitalize(s: string): string {
  return s.charAt(0).toUpperCase() + s.slice(1);
}

// ------------------------------------------------------------------ panel

function renderPanel() {
  // A held − or + is about to be removed with the rest of the panel.
  stopHold();
  const el = $("panel");
  el.innerHTML = "";
  const p = state.phase;
  // The score takes missed slips (crosshair, notes lit under the mouse)
  // while the player is adding them.
  score.picking = p.kind === "report" && p.review?.picking === true;
  switch (p.kind) {
    case "empty":
      el.append(h("p", { class: "muted" }, "Choose a piece."));
      break;
    case "preview":
      el.append(...previewPanel(p));
      break;
    case "ready":
      el.append(...readyPanel());
      break;
    case "starting":
      el.append(h("div", { class: "recbar" }, h("span"), h("div", { class: "big-status" }, "Opening the piano…"), stopButton()));
      break;
    case "recording":
      el.append(...recordingPanel(p));
      break;
    case "saving":
      el.append(h("div", { class: "recbar" }, h("span"), h("div", { class: "big-status" }, "Grading…"), h("span")), ...p.notices.map((n) => h("p", { class: "notice" }, n)));
      break;
    case "report":
      el.append(...reportPanel(p));
      break;
  }
  syncKeyboard();
}

function credit(text: string | null | undefined): Node[] {
  return text ? [h("p", { class: "credit muted" }, text)] : [];
}

function previewPanel(p: Extract<Phase, { kind: "preview" }>): Node[] {
  const piece = p.piece;
  const segs = piece.segments;
  return [
    h("h3", { class: "first" }, "Not in your practice yet"),
    h("p", { class: "muted small" }, `Adding it defines ${segs.length} segment${segs.length === 1 ? "" : "s"}, each with hand and tempo variants. Tap one above the score to shade its bars.`),
    h(
      "button",
      { class: "primary wide", onclick: () => void addPiece(piece.piece_id) },
      p.segment === null ? "Add this piece" : `Add this piece and open ${barsLabel(segs[p.segment].spec).toLowerCase()}`,
    ),
    h("div", { class: "tags" }, ...piece.tags.map((t) => h("span", { class: "tag static" }, tagLabel(t)))),
    ...credit(piece.credit),
  ];
}

/** Which hands, and how fast: the open segment's variants, as two rows. */
function variantPicker(): Node[] {
  const g = currentGroup();
  const v = state.view;
  if (!g || !v || g.variants.length < 2) return [];
  const hands = handsOf(v);
  const pct = percentOf(v);
  const short: Record<Hands, string> = { both: "Both", right: "Right", left: "Left" };
  const handsRow = h(
    "div",
    { class: "segmented", role: "radiogroup", "aria-label": "Hands" },
    ...HAND_ROWS.map((x) => {
      const target = variantAt(g, x, pct) ?? g.variants.find((o) => handsOf(o) === x);
      return h(
        "button",
        {
          role: "radio",
          "aria-checked": String(x === hands),
          "aria-label": handName(x),
          disabled: !target,
          title: target ? null : `${handName(x)}: nothing to play in these bars`,
          onclick: () => x !== hands && target && void selectSegment(target.id),
        },
        h("span", {}, short[x], gradeDot(target?.last ?? null)),
      );
    }),
  );
  const speedRow = h(
    "div",
    { class: "segmented", role: "radiogroup", "aria-label": "Speed" },
    ...TEMPO_COLUMNS.map((x) => {
      const target = variantAt(g, hands, x);
      return h(
        "button",
        {
          role: "radio",
          "aria-checked": String(x === pct),
          "aria-label": `${x}%`,
          disabled: !target,
          onclick: () => x !== pct && target && void selectSegment(target.id),
        },
        h("span", {}, `${x}%`, gradeDot(target?.last ?? null)),
        target ? h("small", {}, `${target.target_bpm} bpm`) : null,
      );
    }),
  );
  return [h("div", { class: "variant-picker" }, h("div", { class: "field" }, h("span", {}, "Hands"), handsRow), h("div", { class: "field" }, h("span", {}, "Speed"), speedRow))];
}

function readyPanel(): Node[] {
  const v = state.view!;
  const s = state.settings;
  const cue = v.cue;
  const out: Node[] = [...variantPicker()];
  out.push(
    h(
      "div",
      { class: "card cue" },
      h("div", { class: "label" }, "Starts at"),
      cue.first
        ? h("div", {}, capitalize(cue.first.position), cue.first.after_rest ? " (after a rest)" : "", h("div", { class: "first-notes" }, cue.first.hands.join(" · ")))
        : h("div", {}, "No notes to play"),
    ),
    h("button", { class: "record", onclick: () => void startTake(), title: "Space" }, h("span", { class: "dot" }), "Record"),
    h("p", { class: "muted small center hint" }, "Space starts and stops. It ends by itself after the last bar."),
  );
  // What would stop a take, or change where it is played, shows here; the
  // fix is in Settings.
  const problem = s.keyboard
    ? "You will play on the computer keyboard, not the piano."
    : state.portsError ?? (state.ports && state.ports.inputs.length > 1 && !s.port ? "Several MIDI inputs: choose the piano." : null);
  if (problem) out.push(h("div", { class: "notice with-action" }, h("span", {}, problem), h("button", { class: "ghost", onclick: () => openSettings() }, "Settings")));
  out.push(takeOptions(v.target_bpm));
  if (state.takes.length) {
    out.push(
      h("h3", {}, "Earlier takes"),
      h(
        "ul",
        { class: "takes" },
        ...state.takes.slice(0, 6).map((t) =>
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
  out.push(...credit(v.credit));
  return out;
}

const COUNT_IN: [string, string][] = [
  ["0", "None"],
  ["1", "One bar"],
  ["2", "Two bars"],
];

/** "100 bpm · 1-bar count-in · cold": the take's options at a glance. */
function optionsSummary(target: number): string {
  const s = state.settings;
  const t = state.tempo ?? target;
  return [
    `${t} bpm${state.tempo !== null ? ` (target ${target})` : ""}`,
    s.countIn ? `${s.countIn}-bar count-in` : "no count-in",
    s.cold ? "cold" : "practice",
    s.metronome ? "metronome" : null,
  ]
    .filter(Boolean)
    .join(" · ");
}

/** The take's own options, folded under a line that says what they are. */
function takeOptions(target: number): HTMLElement {
  const s = state.settings;
  const set = (patch: Partial<Settings>) => {
    Object.assign(s, patch);
    storageSet("settings", s);
    renderPanel();
  };
  const d = h(
    "details",
    {
      class: "options",
      // Every change of option redraws the panel: the new one opens as this one was.
      ontoggle: (e: Event) => (state.optionsOpen = (e.target as HTMLDetailsElement).open),
    },
    h("summary", {}, "Take options", h("span", { id: "options-summary", class: "muted small" }, optionsSummary(target))),
  );
  d.open = state.optionsOpen;
  d.append(
    h("div", { class: "field" }, h("span", {}, "Tempo"), tempoStepper(target)),
    h("div", { class: "field" }, h("span", {}, "Count-in"), segmented("Count-in", COUNT_IN, String(s.countIn), (x) => set({ countIn: Number(x) }))),
    h(
      "label",
      { class: "toggle" },
      h("input", { type: "checkbox", checked: s.cold, onchange: (e: Event) => set({ cold: (e.target as HTMLInputElement).checked }) }),
      h("span", {}, "Cold attempt", h("small", {}, "The first unguided play of these bars today; it can count as the day's review.")),
    ),
    h(
      "label",
      { class: "toggle" },
      h("input", { type: "checkbox", checked: s.metronome, onchange: (e: Event) => set({ metronome: (e.target as HTMLInputElement).checked }) }),
      h("span", {}, "Metronome while playing", h("small", {}, "Guidance: such a take is not a cold review.")),
    ),
  );
  return d;
}

const TEMPO_MIN = 20;
const TEMPO_MAX = 300;
const TEMPO_STEP = 2;

/** − 72 ♩ + : the take's tempo, with no typing. Holding a button repeats;
 * the value is updated in place, so the button under the finger stays. */
function tempoStepper(target: number): HTMLElement {
  const value = h("output", { class: "stepper-value", "aria-live": "polite" });
  const reset = h("button", { class: "ghost stepper-reset", onclick: () => setTempo(target) }, `Back to ${target}`);
  const show = () => {
    const t = state.tempo ?? target;
    value.replaceChildren(h("strong", {}, String(t)), h("small", {}, "bpm"));
    reset.hidden = state.tempo === null;
    down.disabled = t <= TEMPO_MIN;
    up.disabled = t >= TEMPO_MAX;
    const summary = document.getElementById("options-summary");
    if (summary) summary.textContent = optionsSummary(target);
  };
  const setTempo = (t: number) => {
    t = Math.min(TEMPO_MAX, Math.max(TEMPO_MIN, t));
    state.tempo = t === target ? null : t;
    show();
  };
  const step = (dir: number) => {
    const t = state.tempo ?? target;
    // Off the grid (an odd target), the first step lands on it.
    setTempo(t % TEMPO_STEP ? (dir > 0 ? Math.ceil(t / TEMPO_STEP) : Math.floor(t / TEMPO_STEP)) * TEMPO_STEP : t + dir * TEMPO_STEP);
  };
  const down = holdButton("−", "Slower", () => step(-1));
  const up = holdButton("+", "Faster", () => step(1));
  show();
  return h("div", { class: "stepper-wrap" }, h("div", { class: "stepper", role: "group", "aria-label": "Tempo" }, down, value, up), reset);
}

let holdTimer = 0;
function stopHold() {
  clearTimeout(holdTimer);
  clearInterval(holdTimer);
  holdTimer = 0;
}
window.addEventListener("pointerup", stopHold);
window.addEventListener("pointercancel", stopHold);
window.addEventListener("blur", stopHold);

/** A button that acts when pressed and repeats while held. */
function holdButton(text: string, label: string, act: () => void): HTMLButtonElement {
  const b = h("button", {
    class: "stepper-button",
    "aria-label": label,
    onpointerdown: (e: PointerEvent) => {
      if (e.button !== 0) return;
      stopHold();
      act();
      // At the end of the range already: nothing to repeat.
      if (b.disabled) return;
      // A button the panel no longer shows (it was redrawn) stops too: a
      // removed node gets no pointerleave.
      const live = () => b.isConnected && !b.disabled;
      holdTimer = window.setTimeout(() => {
        holdTimer = window.setInterval(() => (live() ? act() : stopHold()), 90);
      }, 450);
    },
    onpointerleave: stopHold,
    // A click from the keyboard (Enter or Space): pointerdown already acted for a pointer.
    onclick: (e: MouseEvent) => {
      if (e.detail === 0) act();
    },
    oncontextmenu: (e: Event) => e.preventDefault(),
  }, text);
  return b;
}

/** A choice among a few options, as a row (or a column) of buttons. */
function segmented(label: string, options: [string, string][], value: string, onchange: (v: string) => void, column = false): HTMLElement {
  return h(
    "div",
    { class: `segmented${column ? " column" : ""}`, role: "radiogroup", "aria-label": label },
    ...options.map(([v, text]) =>
      h("button", { role: "radio", "aria-checked": String(v === value), onclick: () => v !== value && onchange(v) }, text),
    ),
  );
}

// --------------------------------------------------------------- settings

/** What had the focus when Settings opened, to give it back on closing. */
let settingsOpener: HTMLElement | null = null;

function openSettings() {
  releaseKeys();
  settingsOpener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  state.settingsShown = true;
  renderSettings();
  document.querySelector<HTMLElement>("#settings .sheet-close")?.focus();
}

function closeSettings() {
  state.settingsShown = false;
  renderSettings();
  // The opener may have been redrawn or hidden since: then the Settings
  // button on the screen shown.
  const shown = (b: HTMLElement | null): b is HTMLElement => !!b?.isConnected && b.offsetParent !== null;
  (shown(settingsOpener) ? settingsOpener : [...document.querySelectorAll<HTMLElement>("#app .settings-open")].find(shown))?.focus();
  settingsOpener = null;
}

/** A control in the sheet, named so that it can be found again once the
 * sheet is redrawn: its kind, its group, and its text or label. */
function controlKey(el: Element): string {
  return [el.tagName, el.closest("[role=radiogroup]")?.getAttribute("aria-label") ?? "", (el.closest("label") ?? el).textContent].join("|");
}

/** The piano, the clicks and the computer keyboard: set once, so kept out
 * of the way in a sheet over the window. */
function renderSettings() {
  const el = $("settings");
  // Redrawn on every change: the control that had the focus keeps it.
  const focused = el.contains(document.activeElement) ? controlKey(document.activeElement!) : null;
  el.hidden = !state.settingsShown;
  el.innerHTML = "";
  if (!state.settingsShown) return;
  const s = state.settings;
  const ports = state.ports;
  const set = (patch: Partial<Settings>) => {
    Object.assign(s, patch);
    storageSet("settings", s);
    renderSettings();
    renderPanel();
  };
  const inputs: [string, string][] = [["", "Automatic: the only input"]];
  for (const n of ports?.inputs ?? []) inputs.push([n, n]);
  // A saved port that is not connected now stays choosable, as with a select.
  if (s.port && !inputs.some(([v]) => v === s.port)) inputs.push([s.port, `${s.port} (not found)`]);
  const outputs: [string, string][] = [["", s.keyboard ? "This window (no MIDI)" : "Named like the input"]];
  for (const n of ports?.outputs ?? []) outputs.push([n, n]);
  if (s.clickPort && !outputs.some(([v]) => v === s.clickPort)) outputs.push([s.clickPort, `${s.clickPort} (not found)`]);
  const sheet = h(
    "div",
    { class: "sheet", role: "dialog", "aria-modal": "true", "aria-labelledby": "settings-title" },
    h("div", { class: "sheet-head" }, h("h2", { id: "settings-title" }, "Settings"), h("button", { class: "primary sheet-close", onclick: closeSettings }, "Done")),
    state.portsError ? h("p", { class: "notice" }, state.portsError) : null,
    h(
      "label",
      { class: "toggle" },
      h("input", { type: "checkbox", checked: s.keyboard, onchange: (e: Event) => set({ keyboard: (e.target as HTMLInputElement).checked }) }),
      h("span", {}, "Computer keyboard instead of the piano", h("small", {}, "To try things out without MIDI: a piano appears at the bottom, played by touch, with the mouse or with the letters on its keys. Notes sound in this window; during a take, they and the clicks go to the MIDI output chosen under Clicks to, if any.")),
    ),
    h("div", { class: "field stacked" }, h("span", {}, "MIDI input"), segmented("MIDI input", inputs, s.port ?? "", (v) => set({ port: v || null }), true)),
    h("button", { class: "ghost", onclick: () => void loadPorts() }, "Look for the piano again"),
    h(
      "div",
      { class: "field stacked" },
      h("span", {}, "Click sound"),
      segmented(
        "Click sound",
        [
          ["piano", "High piano note"],
          ["drums", "Woodblock (drum channel)"],
          ["off", "None: count on screen"],
        ],
        s.click,
        (v) => set({ click: v as ClickSound }),
        true,
      ),
    ),
    h("div", { class: "field stacked" }, h("span", {}, "Clicks to"), segmented("Clicks to", outputs, s.clickPort ?? "", (v) => set({ clickPort: v || null }), true)),
    state.library ? h("p", { class: "muted small log" }, "Event log: ", state.library.db_path) : null,
  );
  el.append(sheet);
  if (focused) [...sheet.querySelectorAll<HTMLElement>("button, input")].find((c) => controlKey(c) === focused)?.focus();
}

// --------------------------------------------------------------- profiles

/** On the pieces screen, whose pieces they are; tapping it opens Profiles. */
function renderProfileButton() {
  const el = document.getElementById("library-profile");
  if (!el) return;
  el.innerHTML = "";
  const name = state.library?.profile;
  if (!name) return;
  el.append(
    h(
      "button",
      { class: "ghost profile-open", "aria-label": `Profile: ${name}. Change profile`, title: "Who is practising", onclick: () => openProfiles() },
      h("span", { class: "avatar", "aria-hidden": "true" }, initial(name)),
      h("span", { class: "profile-name" }, name),
    ),
  );
}

function initial(name: string): string {
  return [...name.trim()][0]?.toUpperCase() ?? "?";
}

let profilesOpener: HTMLElement | null = null;
/** Counts the changes to the profiles made from this window: a list asked
 * for before one of them is out of date when it arrives. */
let profilesGen = 0;

/** Keep the open profile's name, as the list read from disk gives it (the
 * CLI may have renamed it), on the button and in the library. */
function syncProfileName() {
  const ps = state.profiles;
  const open = ps && (ps.current === null ? ps.profiles[0] : ps.profiles.find((p) => p.id === ps.current));
  if (open && state.library && state.library.profile !== open.name) {
    state.library.profile = open.name;
    renderProfileButton();
  }
}

function openProfiles() {
  releaseKeys();
  profilesOpener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  state.profilesShown = true;
  state.profileEdit = null;
  state.profileMessage = null;
  renderProfiles();
  document.querySelector<HTMLElement>("#profiles .sheet-close")?.focus();
  // The list may have changed outside the window (`piano profile add`).
  const gen = profilesGen;
  void state.api
    .profiles()
    .then((p) => {
      if (gen !== profilesGen || state.profileBusy) return;
      state.profiles = p;
      syncProfileName();
      if (state.profilesShown && !state.profileEdit) renderProfiles();
    })
    .catch(fail);
}

/** Close the sheet; give the focus back to what opened it, unless the
 * pieces are about to be redrawn (`refocus` false). */
function closeProfiles(refocus = true) {
  state.profilesShown = false;
  state.profileEdit = null;
  renderProfiles();
  if (refocus) {
    const back = profilesOpener?.isConnected ? profilesOpener : document.querySelector<HTMLElement>("#library .profile-open");
    back?.focus();
  }
  profilesOpener = null;
}

function startEdit(mode: "new" | "rename", name: string) {
  state.profileEdit = { mode, name };
  state.profileMessage = null;
  renderProfiles();
}

/** Leave the name box, and put the focus on the button that opened it. */
function cancelEdit() {
  const mode = state.profileEdit?.mode;
  state.profileEdit = null;
  state.profileMessage = null;
  renderProfiles();
  document.querySelector<HTMLElement>(`#profiles [data-action="${mode}"]`)?.focus();
}

/** A change to the profiles, one at a time: the sheet's buttons are off
 * until it is done. Returns the new list, or null if it was refused. */
async function profileRequest(act: () => Promise<Profiles>): Promise<Profiles | null> {
  if (state.profileBusy) return null;
  state.profileBusy = true;
  state.profileMessage = null;
  profilesGen++;
  renderProfiles();
  try {
    const ps = await act();
    state.profiles = ps;
    return ps;
  } catch (e) {
    state.profileMessage = e instanceof Error ? e.message : String(e);
    return null;
  } finally {
    state.profileBusy = false;
    if (state.profilesShown) renderProfiles();
  }
}

/** Show another profile's pieces: whatever was open belonged to the last one. */
async function changeProfile(act: () => Promise<Profiles>) {
  if (isFocus(state.phase) || state.profileBusy) return;
  // A correction still being saved belongs to the profile open now.
  if (pendingReview) {
    state.profileBusy = true;
    renderProfiles();
    while (pendingReview) await pendingReview;
    state.profileBusy = false;
  }
  if (!(await profileRequest(act))) return;
  navGen++;
  state.view = null;
  state.takes = [];
  state.tempo = null;
  setPhase({ kind: "empty" });
  state.library = null;
  closeProfiles(false);
  setScreen("library");
  try {
    await refreshLibrary();
  } catch (e) {
    fail(e);
  }
  document.querySelector<HTMLElement>("#library .profile-open")?.focus();
}

async function saveProfileName() {
  const edit = state.profileEdit;
  const current = state.profiles?.current;
  if (!edit || state.profileBusy) return;
  const name = edit.name.trim();
  if (!name) {
    state.profileMessage = "Type a name first.";
    renderProfiles();
    return;
  }
  if (edit.mode === "new") {
    await changeProfile(() => state.api.createProfile(name));
    return;
  }
  if (current == null) return;
  if (await profileRequest(() => state.api.renameProfile(current, name))) {
    syncProfileName();
    cancelEdit();
  }
}

/** Who is practising: each profile has the pieces it added, its segments
 * and its takes. Tap one to open it; the open one can be renamed. */
function renderProfiles() {
  const el = $("profiles");
  // Redrawn on every change: the control that had the focus keeps it.
  const focused = el.contains(document.activeElement) ? controlKey(document.activeElement!) : null;
  el.hidden = !state.profilesShown;
  el.innerHTML = "";
  if (!state.profilesShown) return;
  const ps = state.profiles;
  const taking = isFocus(state.phase);
  const waiting = state.profileBusy;
  const edit = state.profileEdit;
  const currentName = ps?.profiles.find((p) => p.id === ps.current)?.name ?? state.library?.profile ?? "";
  const list = h("div", { class: "profile-list", role: "group", "aria-label": "Profiles" });
  for (const p of ps?.profiles ?? []) {
    const open = ps!.current === null || p.id === ps!.current;
    list.append(
      h(
        "button",
        {
          class: `profile${open ? " open" : ""}`,
          "aria-current": open ? "true" : undefined,
          disabled: taking || waiting,
          onclick: () => (open ? closeProfiles() : void changeProfile(() => state.api.switchProfile(p.id))),
        },
        h("span", { class: "avatar", "aria-hidden": "true" }, initial(p.name)),
        h("span", { class: "profile-name" }, p.name),
        open ? h("span", { class: "muted small" }, "Open") : null,
      ),
    );
  }
  const form = edit
    ? h(
        "form",
        {
          class: "profile-form",
          onsubmit: (e: Event) => {
            e.preventDefault();
            void saveProfileName();
          },
        },
        h(
          "label",
          { class: "field stacked" },
          h("span", {}, edit.mode === "new" ? "Name of the new profile" : `New name for ${currentName}`),
          h("input", {
            type: "text",
            id: "profile-name-input",
            maxlength: 40,
            autocomplete: "off",
            value: edit.name,
            oninput: (e: Event) => (edit.name = (e.target as HTMLInputElement).value),
            onkeydown: (e: KeyboardEvent) => {
              if (e.key === "Escape") {
                e.stopPropagation();
                cancelEdit();
              }
            },
          }),
        ),
        h(
          "div",
          { class: "profile-actions" },
          h("button", { type: "submit", class: "primary", disabled: waiting || (edit.mode === "new" && taking) }, edit.mode === "new" ? "Make it and open it" : "Rename"),
          h("button", { type: "button", class: "ghost", disabled: waiting, onclick: cancelEdit }, "Cancel"),
        ),
      )
    : ps?.current != null
    ? h(
        "div",
        { class: "profile-actions" },
        h("button", { class: "ghost", "data-action": "new", disabled: taking || waiting, onclick: () => startEdit("new", "") }, "+ New profile"),
        h("button", { class: "ghost", "data-action": "rename", disabled: waiting, onclick: () => startEdit("rename", currentName) }, `Rename ${currentName}`),
      )
    : null;
  const sheet = h(
    "div",
    { class: "sheet", role: "dialog", "aria-modal": "true", "aria-labelledby": "profiles-title", "aria-busy": waiting ? "true" : undefined },
    h("div", { class: "sheet-head" }, h("h2", { id: "profiles-title" }, "Who is practising?"), h("button", { class: "primary sheet-close", onclick: () => closeProfiles() }, "Done")),
    h("p", { class: "muted small" }, "Each profile has the pieces it added, with their segments, and its own takes and grades."),
    ps?.current === null ? h("p", { class: "notice" }, "PIANO_DB names the event log, so there are no other profiles.") : null,
    taking ? h("p", { class: "notice" }, "Stop the take before changing profile.") : null,
    list,
    form,
    state.profileMessage ? h("p", { class: "notice", role: "alert" }, state.profileMessage) : null,
  );
  el.append(sheet);
  const input = sheet.querySelector<HTMLInputElement>("#profile-name-input");
  if (input && !focused) {
    // The name box has just opened.
    input.focus();
    input.select();
  } else if (focused) {
    const again = [...sheet.querySelectorAll<HTMLElement>("button, input")].find((c) => controlKey(c) === focused);
    // A control that is off now (while waiting) cannot hold the focus: the dialog keeps it.
    if (again && !(again as HTMLButtonElement).disabled) again.focus();
    else (input ?? sheet.querySelector<HTMLElement>(".sheet-close"))?.focus();
  }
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
  renderSettings();
}

// -------------------------------------------------------------- recording

/** The take has been asked of the backend (startTake has called it). */
let takeAsked = false;

/** Stop (or Space) during a take. Before the take is asked for, while the
 * score is still being engraved large, there is nothing to stop yet: go
 * back instead, and startTake sees it and does not ask. */
function stopTake() {
  if (state.phase.kind === "starting" && !takeAsked) {
    setPhase({ kind: "ready" });
    return;
  }
  void state.api.stopTake();
}

function stopButton(): HTMLElement {
  return h("button", { class: "stop", onclick: stopTake, title: "Space" }, h("span", { class: "square" }), "Stop");
}

/** During a take, a strip above the score: how long and how many notes,
 * the count-in or the bar being played, and Stop. */
function recordingPanel(p: Extract<Phase, { kind: "recording" }>): Node[] {
  const v = state.view!;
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
        h(
          "span",
          { class: "bar-side" },
          h("span", { class: "bar-of" }, [repeated ? `pass ${b.pass}` : null, `${p.bar + 1} of ${bars.length}`].filter(Boolean).join(" · ")),
          h("span", { class: "bar-track" }, ...bars.map((_, i) => h("span", { class: i === p.bar ? "now" : i < p.bar! ? "past" : "" }))),
        ),
      ),
    );
  } else {
    counter.append(h("span", { class: "play" }, "Play"));
  }
  const secs = Math.floor((Date.now() - p.since) / 1000);
  return [
    h(
      "div",
      { class: "recbar" },
      h(
        "div",
        { class: "rec-line" },
        h("span", { class: "rec-dot" }),
        h("span", {}, `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, "0")}`),
        h("span", { class: "muted" }, `${p.notes} note${p.notes === 1 ? "" : "s"}`),
      ),
      counter,
      stopButton(),
    ),
    ...p.notices.map((n) => h("p", { class: "notice" }, n)),
  ];
}

async function startTake() {
  const v = state.view;
  if (!v || state.phase.kind !== "ready" && state.phase.kind !== "report") return;
  const s = state.settings;
  score.setResults([], []);
  takeAsked = false;
  // A segment or preview still loading must not replace the take.
  navGen++;
  setPhase({ kind: "starting" });
  if (s.keyboard) {
    // Notes held from before the take are not part of it.
    releaseKeys();
    state.keyTake = true;
    // Record (a click or Space) is a gesture, which lets audio start.
    synth.start();
  }
  // The score is engraved large before the count-in, not during it.
  await score.setLarge(true);
  // Stopped (Space) before it started.
  if ((state.phase as Phase).kind !== "starting") return;
  takeAsked = true;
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
  if (p.kind === "saving") {
    if (e.event === "echoes_removed") {
      p.notices.push(`${e.count} clicks echoed back by the piano were left out.`);
      renderPanel();
    } else if (e.event === "capture_failed") {
      p.notices.push(`Capture failed: ${e.reason}`);
      renderPanel();
    }
    return;
  }
  if (p.kind !== "recording") return;
  if (state.keyTake && windowSound() && state.settings.click !== "off") {
    if (e.event === "count" || e.event === "tick") synth.click(e.n === 1);
    // Without the metronome the count-in ends unheard, matching MIDI capture.
    else if (e.event === "play" && state.settings.metronome) {
      synth.click((p.count?.of ?? 0) % state.view!.cue.beats_per_bar === 0);
    }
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
    case "end":
      setPhase({ kind: "saving", notices: p.notices });
      return;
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
  void showReport(s.take_id, s);
}

// ----------------------------------------------------------------- report

async function openTake(id: number) {
  await showReport(id, null);
}

async function showReport(takeId: number, saved: Saved | null) {
  let gen = ++navGen;
  try {
    // A report shown straight after the take counts as agreeing with the
    // evaluator until the player says otherwise.
    if (saved?.graded) await state.api.reviewTake(takeId, null, [], []);
    const result = await state.api.takeResult(takeId);
    if (gen !== navGen) return;
    if (state.view && result.take.segment_id !== state.view.segment_id) {
      if (!(await selectSegment(result.take.segment_id))) return;
      gen = navGen;
    }
    const { marks, markers } = resultsOnScore(state.view!, result.evaluation);
    score.setResults(marks, markers);
    setPhase({ kind: "report", result, saved, review: reviewState(result) });
    await refreshTakes(gen);
    if (gen !== navGen) return;
    await refreshLibrary();
  } catch (e) {
    if (gen !== navGen) return;
    // An ungraded take goes from "Grading…" straight here: without a
    // report, back to the segment rather than stuck in the take's view.
    if (state.phase.kind === "saving") setPhase({ kind: "ready" });
    fail(e);
  }
}

/** The grade and what to do next first; the findings after; the rest folded. */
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
    h("p", { class: "summary" }, summaryLine(e)),
  );
  if (r.label) {
    const agree = r.label.rating === grade;
    out.push(
      h(
        "p",
        { class: "small" },
        `You said ${GRADE_LABEL[r.label.rating]}${agree ? ", and so does the evaluator." : "."}`,
        r.label.held_out ? " This take is held out for the final check." : "",
      ),
    );
  }
  const rv = p.review;
  if (rv) out.push(...gradeReview(p, rv, grade as Rating));
  out.push(
    h(
      "div",
      { class: "row" },
      h("button", { class: "record", onclick: () => void startTake(), title: "Space" }, h("span", { class: "dot" }), "Record again"),
      h("button", { class: "ghost", onclick: () => (score.setResults([], []), setPhase({ kind: "ready" })) }, "Done"),
    ),
  );
  const pitch = e.findings.map((f, i) => [f, i] as const).filter(([f]) => ["wrong_note", "missed_note", "extra_note"].includes(f.kind));
  const flow = e.findings.map((f, i) => [f, i] as const).filter(([f]) => ["hesitation", "stop", "restart"].includes(f.kind));
  if (rv && (pitch.length || flow.length)) out.push(h("p", { class: "muted small" }, "Tap ✗ beside anything that was not a mistake."));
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
        ...list.map(([f, i]) => {
          const disputed = rv?.disputed.includes(i) ?? false;
          const where = `${f.kind === "extra_note" ? "near " : ""}${fmtPosition(f.position)}`;
          return h(
            "li",
            { class: disputed ? "disputed" : "" },
            h(
              "button",
              { class: `finding finding-${f.kind}`, "data-finding": String(i), onclick: () => score.flash(findingTarget(f, i)) },
              h("span", { class: "where" }, where, findingHand(f) ? ` · ${findingHand(f)}` : ""),
              h("span", {}, findingText(f)),
            ),
            rv
              ? h(
                  "button",
                  {
                    class: "ghost dispute",
                    "aria-pressed": String(disputed),
                    "aria-label": `${findingText(f)}, ${where}: not a mistake`,
                    title: disputed ? "It was a mistake after all" : "Not a mistake",
                    onclick: () => {
                      rv.disputed = disputed ? rv.disputed.filter((j) => j !== i) : [...rv.disputed, i].sort((x, y) => x - y);
                      void saveReview(p);
                    },
                  },
                  "✗",
                )
              : null,
          );
        }),
      ),
    );
  }
  if (rv) out.push(...missedReview(p, rv));
  out.push(...tempoSection(e));
  const cold =
    r.take.mode === "cold"
      ? r.take.cold_review
        ? p.saved
          ? "This counts as today's cold review."
          : `This was the cold review of ${r.take.practice_day}.`
        : `Not a cold review${p.saved?.cold_note ? `: ${p.saved.cold_note}` : ""}.`
      : null;
  out.push(
    h(
      "details",
      { class: "full" },
      h("summary", {}, "Timing and details"),
      h("p", { class: "muted small" }, `Take ${r.take.id} · ${r.take.practice_day} · ${r.take.mode === "cold" ? "cold attempt" : "practice"}`),
      cold ? h("p", { class: "small" }, cold) : null,
      h("ul", { class: "plain" }, ...detailLines(e).map((t) => h("li", {}, t))),
      h("pre", {}, r.report),
    ),
  );
  return out;
}

/** The tempo along the take and how even it was, with the most uneven onset. */
function tempoSection(e: Evaluation): Node[] {
  if (e.outcome.status !== "graded") return [];
  const v = tempoView(e);
  const flash = (noteId: number | null) => noteId !== null && score.flash({ noteId });
  const worst = v?.worst;
  const out: (Node | null)[] = [
    h("h3", {}, "Tempo"),
    v ? h("div", { class: "tempo" }, tempoChart(v, (pt) => flash(pt.noteId))) : null,
    h("ul", { class: "plain small" }, ...tempoLines(e).map((t) => h("li", {}, t))),
    worst && worst.noteId !== null
      ? h(
          "button",
          { class: "ghost uneven", onclick: () => flash(worst.noteId), title: "Show it on the score" },
          `Most uneven: ${offText(worst)}`,
        )
      : null,
  ];
  return out.filter((n): n is Node => n !== null);
}

function reviewState(r: TakeResult): ReviewState | null {
  const o = r.evaluation.outcome;
  if (o.status !== "graded") return null;
  const v = r.review;
  return {
    rating: v && v.rating !== o.rating ? v.rating : null,
    disputed: v?.disputed ?? [],
    missed: v?.missed ?? [],
    heldOut: v?.held_out ?? null,
    gradeOpen: false,
    picking: false,
    slipKind: "pitch",
    pass: 1,
    message: null,
    saving: false,
    again: false,
  };
}

/**
 * Save the corrections as they stand, as a new snapshot of the review. One
 * save at a time: edits made while one is on its way go in the next, so
 * snapshots are appended in the order they were made. A failed save puts the
 * corrections back as they were last saved.
 */
/** The review being saved, if any: a change of profile waits for it, since
 * take ids belong to the profile open when it started. */
let pendingReview: Promise<void> | null = null;

async function saveReview(p: Extract<Phase, { kind: "report" }>) {
  const rv = p.review;
  if (!rv) return;
  if (rv.saving) {
    rv.again = true;
    renderPanel();
    return;
  }
  rv.saving = true;
  renderPanel();
  const run = (async () => {
    try {
      do {
        rv.again = false;
        const saved: Review = await state.api.reviewTake(p.result.take.id, rv.rating, [...rv.disputed], [...rv.missed]);
        p.result.review = saved;
        rv.heldOut = saved.held_out;
      } while (rv.again);
    } catch (e) {
      const last = reviewState(p.result);
      if (last) Object.assign(rv, { rating: last.rating, disputed: last.disputed, missed: last.missed, heldOut: last.heldOut });
      rv.again = false;
      fail(e);
    } finally {
      rv.saving = false;
      if (state.phase === p) renderPanel();
    }
  })();
  pendingReview = run;
  await run;
  if (pendingReview === run) pendingReview = null;
}

/** Whether the player agrees with the grade, and a way to say they do not. */
function gradeReview(p: Extract<Phase, { kind: "report" }>, rv: ReviewState, grade: Rating): Node[] {
  const corrected = rv.rating !== null || rv.disputed.length > 0 || rv.missed.length > 0;
  const status = rv.saving
    ? "Saving your corrections…"
    : corrected
    ? `Your corrections are saved${rv.rating ? `: you would give it ${GRADE_LABEL[rv.rating]}` : ""}.`
    : rv.heldOut === null
      ? "Anything wrong? Correct the grade or a finding below."
      : "Counted as agreeing with the evaluator; correct anything that is wrong.";
  const out: Node[] = [h("p", { class: "muted small review-status" }, status, rv.heldOut ? " This take is held out for the final check." : "")];
  if (!rv.gradeOpen && rv.rating === null) {
    out.push(h("div", { class: "row" }, h("button", { class: "ghost", onclick: () => ((rv.gradeOpen = true), renderPanel()) }, "Not the right grade?")));
    return out;
  }
  const chosen = rv.rating ?? grade;
  out.push(
    h("p", { class: "small" }, "What would you give it?"),
    h(
      "div",
      { class: "ratings", role: "radiogroup", "aria-label": "Your grade" },
      ...RATINGS.map((x) =>
        h(
          "button",
          {
            class: `rating grade-${x.rating}${chosen === x.rating ? " chosen" : ""}`,
            role: "radio",
            "aria-checked": String(chosen === x.rating),
            onclick: () => {
              rv.rating = x.rating === grade ? null : x.rating;
              rv.gradeOpen = rv.rating !== null;
              void saveReview(p);
            },
          },
          h("strong", {}, x.label),
          h("small", {}, x.hint),
        ),
      ),
    ),
  );
  return out;
}

/** Slips the evaluator did not find, placed by tapping the score. */
function missedReview(p: Extract<Phase, { kind: "report" }>, rv: ReviewState): Node[] {
  const v = state.view!;
  const out: Node[] = [];
  if (rv.missed.length || rv.picking) out.push(h("h3", {}, "Missed by the evaluator"));
  if (!rv.picking) {
    out.push(h("div", { class: "row" }, h("button", { class: "ghost", onclick: () => ((rv.picking = true), renderPanel()) }, "Missed a slip?")));
  } else {
    out.push(
      h("p", { class: "muted small" }, "Choose what happened, then tap the note (or the bar) on the score."),
      h(
        "div",
        { class: "kinds", role: "radiogroup", "aria-label": "What happened" },
        ...SLIP_KINDS.map((k) =>
          h(
            "button",
            {
              class: `kind${rv.slipKind === k.kind ? " chosen" : ""}`,
              role: "radio",
              "aria-checked": String(rv.slipKind === k.kind),
              onclick: () => ((rv.slipKind = k.kind), renderPanel()),
            },
            k.label,
          ),
        ),
      ),
    );
    // Shown, not a tooltip: a finger has no hover.
    const hint = SLIP_KINDS.find((k) => k.kind === rv.slipKind)?.hint;
    if (hint) out.push(h("p", { class: "muted small kind-hint" }, `${capitalize(hint)}.`));
    if (hasRepeats(v)) {
      const passes = [...new Set(v.bars.filter((b) => b.passes.length > 1).flatMap((b) => b.passes))].sort((a, b) => a - b);
      if (passes.length && !passes.includes(rv.pass)) rv.pass = passes[0];
      out.push(
        h(
          "div",
          { class: "passes", role: "radiogroup", "aria-label": "Pass" },
          h("span", { class: "muted small" }, "In repeated bars, on pass"),
          ...passes.map((n) =>
            h(
              "button",
              { class: `kind${rv.pass === n ? " chosen" : ""}`, role: "radio", "aria-checked": String(rv.pass === n), "aria-label": `Pass ${n}`, onclick: () => ((rv.pass = n), renderPanel()) },
              String(n),
            ),
          ),
        ),
      );
    }
    if (rv.message) out.push(h("p", { class: "notice" }, rv.message));
  }
  if (rv.missed.length) {
    out.push(
      h(
        "ul",
        { class: "slips" },
        ...rv.missed.map((s, i) =>
          h(
            "li",
            {},
            describeSlip(s),
            h(
              "button",
              {
                class: "ghost remove",
                "aria-label": `Remove ${describeSlip(s)}`,
                onclick: () => {
                  rv.missed = rv.missed.filter((_, j) => j !== i);
                  void saveReview(p);
                },
              },
              "×",
            ),
          ),
        ),
      ),
    );
  }
  if (rv.picking) out.push(h("div", { class: "row" }, h("button", { class: "ghost", onclick: () => ((rv.picking = false), (rv.message = null), renderPanel()) }, "Done adding")));
  return out;
}

function onSpot(spot: ScoreSpot) {
  const p = state.phase;
  if (p.kind !== "report" || !p.review?.picking || !state.view) return;
  const rv = p.review;
  const s = slipAt(state.view, spot, rv.slipKind, rv.pass);
  if (typeof s === "string") {
    rv.message = s;
    renderPanel();
    return;
  }
  rv.message = null;
  const next = addSlip(rv.missed, s);
  if (next === rv.missed) return renderPanel();
  rv.missed = next;
  void saveReview(p);
}

/** A coloured note or marker tapped on the score: show its finding in the
 * report, since the score's own tooltips need a mouse. */
function onMark(target: { noteId?: number; markerKey?: string }) {
  const p = state.phase;
  if (p.kind !== "report") return;
  // In repeated bars a written note can have a finding on each pass: light them all.
  const els = p.result.evaluation.findings.flatMap((f, i) => {
    const t = findingTarget(f, i);
    const hit = target.noteId !== undefined ? t.noteId === target.noteId : t.markerKey === target.markerKey;
    const el = hit ? document.querySelector<HTMLElement>(`#panel .finding[data-finding="${i}"]`) : null;
    return el ? [el] : [];
  });
  if (!els.length) return;
  for (const lit of document.querySelectorAll("#panel .finding.lit")) lit.classList.remove("lit");
  els[0].scrollIntoView({ block: "nearest", behavior: "smooth" });
  // Restart the animation.
  void els[0].offsetWidth;
  for (const el of els) el.classList.add("lit");
}

// ------------------------------------------------------------------- start

/** The keys of the computer keyboard in keyboard mode; true if one was used. */
function onPianoKey(e: KeyboardEvent, down: boolean): boolean {
  const piano = state.piano;
  if (!piano) return false;
  if (!down) {
    // Always release a key that was held, even if focus moved or a sheet opened.
    const msg = piano.up(e.code);
    if (!msg) return false;
    playNote(msg);
    return true;
  }
  if (e.ctrlKey || e.metaKey || e.altKey || state.settingsShown || state.profilesShown) return false;
  if ((e.target as HTMLElement).closest?.("input, select, textarea")) return false;
  if (e.code === "ArrowLeft" || e.code === "ArrowRight") {
    e.preventDefault();
    shiftLetters(e.code === "ArrowRight" ? 1 : -1);
    return true;
  }
  if (keyOffset(e.code) === null) return false;
  e.preventDefault();
  // The first key pressed is the gesture that lets the window make sound.
  synth.start();
  const msg = e.repeat ? null : piano.down(e.code);
  if (msg) playNote(msg);
  return true;
}

/** Move the computer keyboard's letters up or down an octave. */
function shiftLetters(by: 1 | -1) {
  if (state.piano?.shift(by)) syncKeyboard();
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
  // The same bounds as VirtualPiano.shift.
  ($("octave-down") as HTMLButtonElement).disabled = piano.base - 12 < 12;
  ($("octave-up") as HTMLButtonElement).disabled = piano.base + 12 + SPAN > 127;
}

function onKey(e: KeyboardEvent) {
  if (state.profilesShown) {
    if (e.key === "Escape") closeProfiles();
    return;
  }
  if (state.settingsShown) {
    if (e.key === "Escape") closeSettings();
    return;
  }
  if (onPianoKey(e, true)) return;
  if (e.code !== "Space" || e.repeat) return;
  const t = e.target as HTMLElement;
  if (t.closest("input, select, textarea, button, summary")) return;
  const p = state.phase.kind;
  if ((p === "ready" || p === "report") && state.screen === "practice") {
    e.preventDefault();
    void startTake();
  } else if (p === "recording" || p === "starting") {
    e.preventDefault();
    stopTake();
  }
}

async function main() {
  score = new ScoreView($("score"));
  score.onSpot = onSpot;
  score.onMark = onMark;
  // A tap on the dimmed window around the sheet closes it.
  $("settings").addEventListener("click", (e) => e.target === e.currentTarget && closeSettings());
  $("profiles").addEventListener("click", (e) => e.target === e.currentTarget && closeProfiles());
  try {
    state.api = await backend();
  } catch (e) {
    fail(e);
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
  $("octave-down").addEventListener("click", () => shiftLetters(-1));
  $("octave-up").addEventListener("click", () => shiftLetters(1));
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
    // First, so that the segment last opened is looked up in the right
    // profile; the pieces still load without it.
    state.profiles = await state.api.profiles();
  } catch (e) {
    fail(e);
  }
  try {
    await refreshLibrary();
  } catch (e) {
    fail(e);
  }
}

void main();
