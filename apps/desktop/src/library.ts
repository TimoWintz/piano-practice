// The pieces screen: the search and filters, and the list the backend
// arranges for them (practice::catalogue::Query). Opening, previewing and
// adding a piece start here.

import { modeSwitch } from "./auto";
import { NO_FILTER, SORTS, type LibraryFilter, isFiltered, tagLabel, toQuery } from "./catalogue";
import { $, gradeChip, h } from "./dom";
import { isFocus } from "./phase";
import { currentPiece, hasSegment, lastSegments, pieceKey, renderTopbar, selectSegment } from "./practice";
import { renderProfileButton } from "./profiles";
import { settingsButton } from "./settings";
import { pieceStatusControl } from "./status";
import { fail, nav, navIs, renderError, score, setPhase, setScreen, state } from "./state";
import { storageSet } from "./storage";
import type { Library, LibraryPiece } from "./types";

export function setFilter(change: Partial<LibraryFilter>) {
  state.filter = { ...state.filter, ...change };
  storageSet("libraryView", state.filter);
  syncTools();
  void arrangePieces();
}

/** Counts arrangements, so an older answer cannot replace a newer one. */
let arrangeGen = 0;

/** The library last fetched, which may not be shown yet: the one the
 * backend arranges. */
let latest: Library | null = null;

/** Another profile is open: the library last fetched was the last one's. */
export function forgetLibrary() {
  latest = null;
  state.library = null;
}

/** Ask the backend which pieces of `lib` the filter finds, and in what
 * order, and show them. The library and its arrangement are shown
 * together, so the list is never drawn empty while one is awaited, nor
 * with indices into another library. */
async function arrange(lib: Library) {
  const gen = ++arrangeGen;
  const a = await state.api.arrangeLibrary(toQuery(state.filter));
  if (a.version !== lib.version) {
    // About another library than this one. A newer fetch shows its own;
    // if none is on its way, the log changed since `lib` was fetched (the
    // backend made a newer one to arrange): fetch that.
    if (a.version > lib.version && gen === arrangeGen && lib === (latest ?? state.library)) await refreshLibrary();
    return;
  }
  const fresh = lib !== state.library;
  // A newer filter is on its way for the library shown.
  if (gen !== arrangeGen && !fresh) return;
  state.library = lib;
  state.shown = a.order;
  if (!fresh) return renderPieces();
  renderLibrary();
  if (state.screen === "practice") renderTopbar();
}

/** The filter changed: show what it finds. */
export async function arrangePieces() {
  const lib = latest ?? state.library;
  if (!lib) return;
  try {
    await arrange(lib);
  } catch (e) {
    fail(e);
  }
}

/** The pieces screen. The search, level, tag and order controls are made
 * once (the library's tags and levels do not change while the app runs);
 * after that only the list is redrawn, so the search box keeps its focus. */
export function renderLibrary() {
  const el = $("library");
  const lib = state.library;
  if (!lib || !document.getElementById("library-list")) {
    el.innerHTML = "";
    el.append(h("div", { class: "library-head" }, h("h1", {}, "Piano Practice"), modeSwitch(), h("span", { id: "library-back" }), h("span", { id: "library-profile" }), settingsButton()));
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
export function renderBack() {
  const el = document.getElementById("library-back");
  if (!el) return;
  el.innerHTML = "";
  const title = state.phase.kind === "preview" ? state.phase.piece.title : state.view?.title;
  if (title) el.append(h("button", { class: "primary back-to", onclick: () => setScreen("practice") }, `Back to ${title} ›`));
}

export function libraryTools(lib: Library): HTMLElement {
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
  for (const level of lib.levels) {
    levels.append(
      h(
        "button",
        {
          class: "chip-toggle level-toggle",
          "data-level": String(level),
          "aria-label": `Level ${level}`,
          onclick: () => {
            const on = state.filter.levels.includes(level);
            setFilter({ levels: on ? state.filter.levels.filter((l) => l !== level) : [...state.filter.levels, level].sort((a, b) => a - b) });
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
        h("div", { id: "library-tags", class: "chips", role: "group", "aria-label": "Tag" }, ...lib.tags.map(({ tag, count }) => tagToggle(tag, count))),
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

export function tagToggle(tag: string, count: number): HTMLElement {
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
export function filtersOn(f: LibraryFilter): number {
  return f.levels.length + (f.tag ? 1 : 0) + (f.addedOnly ? 1 : 0);
}

/** Show the filter's state on the controls. */
export function syncTools() {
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

export function renderPieces() {
  const lib = state.library;
  const el = document.getElementById("library-list");
  if (!lib || !el) return;
  el.innerHTML = "";
  const f = state.filter;
  const shown = state.shown.map((i) => lib.pieces[i]).filter((p) => p !== undefined);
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
    const progress = p;
    const groups = p.groups.length;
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
    // An added piece's practice status, under its card: whether Auto
    // schedule practises it.
    const control = pieceStatusControl(p, true);
    el.append(
      h(
        "div",
        { class: `piece-card${control ? " with-status" : ""}` },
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
        control,
      ),
    );
  }
}

/** Open an added piece at the segment last opened in it, or its first. */
export async function openPiece(p: LibraryPiece) {
  if (state.phase.kind !== "preview" && state.view && hasSegment(p, state.view.segment_id)) {
    setScreen("practice");
    return;
  }
  if (!p.groups.length) return;
  const remembered = lastSegments()[pieceKey(p)];
  await selectSegment(hasSegment(p, remembered) ? remembered : p.groups[0].id);
}

/** Show a repertoire piece that is not added yet: its score, and the
 * segments adding it would define. */
export async function previewPiece(id: string) {
  if (isFocus(state.phase)) return;
  const gen = nav();
  try {
    state.error = null;
    renderError();
    const piece = await state.api.previewPiece(id);
    // Something else was opened while the preview loaded: it stays.
    if (!navIs(gen)) return;
    state.view = null;
    state.takes = [];
    setPhase({ kind: "preview", piece, segment: null });
    // The score pane must be shown before it is engraved, to know its width.
    setScreen("practice");
    await score.show({ ...piece, bars: [], hands: "both" });
  } catch (e) {
    if (navIs(gen)) fail(e);
  }
}

/** Add a repertoire piece. From its preview, go on to the segment shaded
 * there (or the first one). */
export async function addPiece(id: string) {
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
  const next = added?.groups.find((g) => g.spec === spec) ?? added?.groups[0];
  if (next) await selectSegment(next.id);
  else {
    setPhase({ kind: "empty" });
    setScreen("library");
  }
}

/** Fetch the library again (after a take, or another profile), and show
 * it once it is arranged. */
export async function refreshLibrary() {
  latest = await state.api.library();
  await arrange(latest);
}
