// One piece's practice: which segment is open (and the one last opened
// in each piece), and the top bar with the piece and its segments as tabs.

import { sessionTopbar, tickSessionClock } from "./auto";
import { $, barsLabel, capitalize, gradeDot, h } from "./dom";
import { releaseKeys } from "./keyboard";
import { baseFor } from "./keys";
import { isFocus } from "./phase";
import { settingsButton } from "./settings";
import { pieceStatusControl } from "./status";
import { fail, inSession, nav, navIs, renderError, score, setPhase, setScreen, state } from "./state";
import { storageGet, storageSet } from "./storage";
import type { LibraryPiece, SegmentGroup } from "./types";
import { handName, variantAt } from "./variants";

/** A piece's name in the record of the segment last opened in it. */
export function pieceKey(p: LibraryPiece): string {
  return p.id ?? p.title;
}

/** Where the segment last opened in each piece is kept: segment ids are
 * those of the open profile's log. */
export function lastSegmentsKey(): string {
  const id = state.profiles?.current;
  if (id === "default") return "lastSegments";
  if (id) return `lastSegments:${id}`;
  // PIANO_DB names the log (or the profiles could not be read).
  return `lastSegments:db:${state.library?.db_path ?? ""}`;
}

export function lastSegments(): Record<string, number> {
  try {
    return JSON.parse(storageGet(lastSegmentsKey()) ?? "{}");
  } catch {
    return {};
  }
}

/** Whether one of the piece's segments or variants has this id. */
export function hasSegment(p: LibraryPiece, id: number | undefined): boolean {
  return id !== undefined && p.groups.some((g) => g.variants.some((v) => v.id === id));
}

/** The library's piece the open segment belongs to. */
export function currentPiece(): LibraryPiece | undefined {
  const id = state.view?.segment_id;
  return id === undefined ? undefined : state.library?.pieces.find((p) => hasSegment(p, id));
}

/** The open segment's bars, with all their hand and tempo variants. */
export function currentGroup(): SegmentGroup | undefined {
  const id = state.view?.segment_id;
  const p = currentPiece();
  return p?.groups.find((g) => g.variants.some((v) => v.id === id));
}

/** Shade one of the previewed piece's segments, or none. */
export function previewSegment(index: number | null) {
  const p = state.phase;
  if (p.kind !== "preview") return;
  setPhase({ ...p, segment: index });
  renderTopbar();
  const bars = index === null ? [] : p.piece.segments[index].bars;
  void score.show({ ...p.piece, bars, hands: "both" });
}

export async function refreshTakes() {
  state.takes = state.view ? await state.api.takes(state.view.segment_id) : [];
}

export async function selectSegment(id: number): Promise<boolean> {
  if (isFocus(state.phase)) return false;
  const gen = nav();
  try {
    state.error = null;
    renderError();
    const view = await state.api.segment(id);
    if (!navIs(gen)) return false;
    state.view = view;
    state.tempo = null;
    if (state.piano) {
      // Put the letters where this segment's notes are.
      releaseKeys();
      state.piano.base = baseFor(state.view.cue.range);
    }
    const piece = currentPiece();
    if (piece) storageSet(lastSegmentsKey(), { ...lastSegments(), [pieceKey(piece)]: id });
    await refreshTakes();
    if (!navIs(gen)) return false;
    // The phase first: the top bar reads it (a preview's is drawn differently).
    setPhase({ kind: "ready" });
    setScreen("practice");
    await score.show(state.view);
    return navIs(gen);
  } catch (e) {
    if (navIs(gen)) fail(e);
    return false;
  }
}

/** Above the score: the way back to the pieces, the piece and segment, the
 * segments as tabs, and Settings. */
export function renderTopbar() {
  const el = $("topbar");
  el.innerHTML = "";
  // In a session: its own bar, with the time left and the way out.
  if (inSession() && state.phase.kind !== "preview") {
    el.append(...sessionTopbar());
    tickSessionClock();
    return;
  }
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
    const hands = v.hands;
    const pct = v.tempo_percent;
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
      ? piece.groups.map((g) =>
          h(
            "button",
            {
              class: "tab",
              "aria-pressed": String(g.id === open?.id),
              // The same hands and tempo in other bars, where there are such.
              onclick: () => g.id !== open?.id && void selectSegment(variantAt(g, hands, pct)?.id ?? g.id),
            },
            barsLabel(g.spec),
            gradeDot(g.last),
          ),
        )
      : [];
  }
  // The open piece's practice status, beside its title.
  const piece = ph.kind === "preview" ? undefined : currentPiece();
  el.append(
    h(
      "div",
      { class: "topbar-row" },
      back,
      h("div", { class: "titles" }, h("h2", {}, title), h("div", { class: "seg-line" }, line.join(" · "))),
      piece ? pieceStatusControl(piece, true) : null,
      settingsButton(),
    ),
  );
  if (tabs.length > 1 || ph.kind === "preview") {
    const row = h("div", { class: "tabs", role: "group", "aria-label": "Segments" }, ...tabs);
    el.append(row);
    row.querySelector('[aria-pressed="true"]')?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }
}
