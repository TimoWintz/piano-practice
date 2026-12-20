// Free play's controls over what Auto schedule practises: each piece's
// practice status (Active, Maintaining, Paused), on its card and above its
// score, and archiving or restoring a segment of the piece open.

import { barsLabel, h } from "./dom";
import { refreshLibrary } from "./library";
import { currentGroup, currentPiece, selectSegment } from "./practice";
import { fail, renderError, state } from "./state";
import type { LibraryPiece, PieceStatus } from "./types";

export const STATUSES: { key: PieceStatus; label: string; hint: string }[] = [
  { key: "active", label: "Active", hint: "Auto schedule starts its new segments and reviews the learnt ones" },
  { key: "maintaining", label: "Maintaining", hint: "Auto schedule reviews its learnt segments, and starts no new ones" },
  { key: "paused", label: "Paused", hint: "Free play only: Auto schedule leaves it alone" },
];

/** Hooks run after a piece's status changed (the Auto-schedule home
 * refreshes itself through one). */
const statusChanged: (() => void)[] = [];

export function statusChange(f: () => void) {
  statusChanged.push(f);
}

/** Set a piece's practice status, and show the library as it now is.
 * Whether the status was saved. */
export async function setStatus(pieceId: number, status: PieceStatus): Promise<boolean> {
  try {
    state.error = null;
    renderError();
    await state.api.setPieceStatus(pieceId, status);
  } catch (e) {
    fail(e);
    return false;
  }
  try {
    await refreshLibrary();
    for (const f of statusChanged) f();
  } catch (e) {
    fail(e);
  }
  return true;
}

/** Active · Maintaining · Paused, for a piece of the library. */
export function statusControl(pieceId: number, status: PieceStatus, title: string, compact = false): HTMLElement {
  const show = () => buttons.forEach((b) => b.setAttribute("aria-checked", String(b.dataset.status === status)));
  const buttons = STATUSES.map((s) =>
    h(
      "button",
      {
        role: "radio",
        "aria-checked": String(s.key === status),
        "data-status": s.key,
        title: s.hint,
        "aria-label": `${title}: ${s.label}`,
        onclick: (e: Event) => {
          e.stopPropagation();
          if (s.key === status) return;
          // Shown at once, and put back if it is not saved (unless another
          // was picked meanwhile).
          const before = status;
          status = s.key;
          show();
          void setStatus(pieceId, s.key).then((saved) => {
            if (!saved && status === s.key) {
              status = before;
              show();
            }
          });
        },
      },
      s.label,
    ),
  );
  return h("div", { class: `segmented status-control${compact ? " compact" : ""}`, role: "radiogroup", "aria-label": `Practice status of ${title}` }, ...buttons);
}

/** The control for a library piece that is added; nothing otherwise. */
export function pieceStatusControl(p: LibraryPiece, compact = false): HTMLElement | null {
  if (!p.added || p.piece_id === null) return null;
  return statusControl(p.piece_id, p.status, p.title, compact);
}

/** A button that asks before it acts: the first tap arms it, the second
 * acts, and it disarms itself after a few seconds. */
export function confirmButton(label: string, confirm: string, act: () => void, cls = "ghost"): HTMLButtonElement {
  let armed = 0;
  const b = h("button", {
    class: cls,
    onclick: () => {
      if (armed) {
        clearTimeout(armed);
        armed = 0;
        b.textContent = label;
        b.classList.remove("armed");
        act();
        return;
      }
      b.textContent = confirm;
      b.classList.add("armed");
      armed = window.setTimeout(() => {
        armed = 0;
        b.textContent = label;
        b.classList.remove("armed");
      }, 4000);
    },
  }, label) as HTMLButtonElement;
  return b;
}

/** Below the practice panel in Free play: archive the open segment's bars
 * (a stopgap for an awkward split), or restore bars archived before. */
export function segmentControls(): Node[] {
  const piece = currentPiece();
  const g = currentGroup();
  if (!piece) return [];
  const out: Node[] = [];
  const row = h("div", { class: "segment-tools" });
  if (g && g.spec !== "all") {
    row.append(
      confirmButton(`Archive ${barsLabel(g.spec).toLowerCase()}`, "Archive? Tap again", () => void archive(piece, g.id)),
    );
  }
  for (const a of piece.archived ?? []) {
    row.append(h("button", { class: "ghost restore", onclick: () => void restore(a.id) }, `Restore ${barsLabel(a.spec).toLowerCase()}`));
  }
  if (row.childElementCount) {
    out.push(
      h("h3", {}, "Segments"),
      h("p", { class: "muted small" }, "An archived segment is no longer offered or scheduled; its takes are kept."),
      row,
    );
  }
  return out;
}

async function archive(piece: LibraryPiece, id: number) {
  try {
    await state.api.archiveSegment(id);
    await refreshLibrary();
    // Open what is left of the piece.
    const p = state.library?.pieces.find((x) => (x.id ?? x.title) === (piece.id ?? piece.title));
    const next = p?.groups[0];
    if (next) await selectSegment(next.id);
  } catch (e) {
    fail(e);
  }
}

async function restore(id: number) {
  try {
    await state.api.restoreSegment(id);
    await refreshLibrary();
    await selectSegment(id);
  } catch (e) {
    fail(e);
  }
}
