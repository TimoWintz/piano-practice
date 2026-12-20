// The panel beside the score: what it shows in each phase, and before a
// take, the hand and tempo variants, where it starts, and the take's options.

import { sessionPanel, sessionTakeOptions } from "./auto";
import { tagLabel } from "./catalogue";
import { $, barsLabel, capitalize, credit, gradeChip, gradeDot, h, holdButton, segmented, stopHold } from "./dom";
import { syncKeyboard } from "./keyboard";
import { addPiece } from "./library";
import type { Phase } from "./phase";
import { currentGroup, selectSegment } from "./practice";
import { openTake, reportPanel } from "./review";
import { openSettings } from "./settings";
import { score, state } from "./state";
import { segmentControls } from "./status";
import { type Settings, storageSet } from "./storage";
import { recordingPanel, startTake, stopButton } from "./take";
import type { Hands } from "./types";
import { HAND_ROWS, TEMPO_COLUMNS, handName, variantAt } from "./variants";

/** What the panel shows: drawn again for the same thing, it keeps where it
 * was scrolled to; drawn for another (a report left, another take, the next
 * step), it starts at the top. */
function shown(p: Phase): [string, unknown] {
  switch (p.kind) {
    case "preview":
      return [`preview:${p.piece.piece_id}`, null];
    case "ready":
      return [`ready:${state.view?.segment_id ?? ""}:${state.stepOpts?.key ?? ""}`, null];
    case "report":
      // A take's result is kept, as is, while its report is open.
      return ["report", p.result];
    default:
      return [p.kind, null];
  }
}

let drawn: [string, unknown] | null = null;

export function renderPanel() {
  // A held − or + is about to be removed with the rest of the panel.
  stopHold();
  const el = $("panel");
  // Drawn again in place: keep where it was scrolled to (see `shown`), and a text field
  // being typed in (a report's comment) focused where the caret was.
  const now = shown(state.phase);
  const same = drawn !== null && drawn[0] === now[0] && drawn[1] === now[1];
  drawn = now;
  const scroll = same ? el.scrollTop : 0;
  const focused = document.activeElement;
  const typing =
    (focused instanceof HTMLTextAreaElement || focused instanceof HTMLInputElement) && focused.id && el.contains(focused)
      ? { id: focused.id, start: focused.selectionStart, end: focused.selectionEnd, scroll: focused.scrollTop }
      : null;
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
      // In a session, the step and its escape hatches.
      el.append(...(sessionTakeOptions() ? sessionPanel() : readyPanel()));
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
  el.scrollTop = scroll;
  if (typing) {
    const again = document.getElementById(typing.id);
    if (again instanceof HTMLTextAreaElement || again instanceof HTMLInputElement) {
      again.focus({ preventScroll: true });
      try {
        again.setSelectionRange(typing.start, typing.end);
      } catch {
        // Some inputs (a number) have no caret to put back.
      }
      again.scrollTop = typing.scroll;
    }
  }
  syncKeyboard();
}

export function previewPanel(p: Extract<Phase, { kind: "preview" }>): Node[] {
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
export function variantPicker(): Node[] {
  const g = currentGroup();
  const v = state.view;
  if (!g || !v || g.variants.length < 2) return [];
  const hands = v.hands;
  const pct = v.tempo_percent;
  const short: Record<Hands, string> = { both: "Both", right: "Right", left: "Left" };
  const handsRow = h(
    "div",
    { class: "segmented", role: "radiogroup", "aria-label": "Hands" },
    ...HAND_ROWS.map((x) => {
      const target = variantAt(g, x, pct) ?? g.variants.find((o) => o.hands === x);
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

export function readyPanel(): Node[] {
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
  out.push(...segmentControls());
  out.push(...credit(v.credit));
  return out;
}

export const COUNT_IN: [string, string][] = [
  ["0", "None"],
  ["1", "One bar"],
  ["2", "Two bars"],
];

/** "100 bpm · 1-bar count-in · cold": the take's options at a glance. */
export function optionsSummary(target: number): string {
  const s = state.settings;
  const t = state.tempo ?? target;
  return [
    `${t} bpm${state.tempo !== null ? ` (target ${target})` : ""}`,
    s.countIn ? `${s.countIn}-bar count-in` : "no count-in",
    s.cold && !s.wait ? "cold" : "practice",
    s.wait ? "wait mode" : null,
    s.metronome && !s.wait ? "metronome" : null,
  ]
    .filter(Boolean)
    .join(" · ");
}

/** The take's own options, folded under a line that says what they are. */
export function takeOptions(target: number): HTMLElement {
  const s = state.settings;
  // The controls show their own state: only the summary changes with them.
  const set = (patch: Partial<Settings>) => {
    Object.assign(s, patch);
    storageSet("settings", s);
    summary.textContent = optionsSummary(target);
    guided();
  };
  const summary = h("span", { id: "options-summary", class: "muted small" }, optionsSummary(target));
  const d = h(
    "details",
    {
      class: "options",
      // A new panel (another phase or segment) opens them as they were.
      ontoggle: (e: Event) => (state.optionsOpen = (e.target as HTMLDetailsElement).open),
    },
    h("summary", {}, "Take options", summary),
  );
  d.open = state.optionsOpen;
  // Wait mode has no metronome and is never a cold attempt: those two are
  // off while it is on, and come back as they were.
  const cold = h("input", { type: "checkbox", checked: s.cold, onchange: (e: Event) => set({ cold: (e.target as HTMLInputElement).checked }) }) as HTMLInputElement;
  const metronome = h("input", { type: "checkbox", checked: s.metronome, onchange: (e: Event) => set({ metronome: (e.target as HTMLInputElement).checked }) }) as HTMLInputElement;
  const guided = () => {
    cold.disabled = metronome.disabled = s.wait;
    cold.checked = s.cold && !s.wait;
    metronome.checked = s.metronome && !s.wait;
  };
  guided();
  d.append(
    h("div", { class: "field" }, h("span", {}, "Tempo"), tempoStepper(target)),
    h("div", { class: "field" }, h("span", {}, "Count-in"), segmented("Count-in", COUNT_IN, String(s.countIn), (x) => set({ countIn: Number(x) }))),
    h("label", { class: "toggle" }, cold, h("span", {}, "Cold attempt", h("small", {}, "The first unguided play of these bars today; it can count as the day's review."))),
    h("label", { class: "toggle" }, metronome, h("span", {}, "Metronome while playing", h("small", {}, "Guidance: such a take is not a cold review."))),
    h(
      "label",
      { class: "toggle" },
      h("input", { type: "checkbox", checked: s.wait, onchange: (e: Event) => set({ wait: (e.target as HTMLInputElement).checked }) }),
      h(
        "span",
        {},
        "Wait mode",
        h("small", {}, "For learning new notes: the score waits for each note or chord, at your own pace, and wrong keys flash red. No count-in or metronome; the take is not graded or a cold review."),
      ),
    ),
  );
  return d;
}

export const TEMPO_MIN = 20;

export const TEMPO_MAX = 300;

export const TEMPO_STEP = 2;

/** − 72 ♩ + : the take's tempo, with no typing. Holding a button repeats;
 * the value is updated in place, so the button under the finger stays. */
export function tempoStepper(target: number): HTMLElement {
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
