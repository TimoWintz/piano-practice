// Small helpers for building the window: elements, the grade chips and
// dots, and the controls more than one screen uses.

export type Child = Node | string | null | undefined | false;

export function h<K extends keyof HTMLElementTagNameMap>(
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

export function $(id: string): HTMLElement {
  return document.getElementById(id)!;
}

export const GRADE_LABEL: Record<string, string> = { again: "Again", hard: "Hard", good: "Good", easy: "Easy", ungraded: "Ungraded" };

export function gradeChip(g: string | null): HTMLElement | null {
  return g ? h("span", { class: `chip grade-${g}` }, GRADE_LABEL[g] ?? g) : null;
}

/** A small dot in a grade's colour, or nothing. */
export function gradeDot(g: string | null): HTMLElement | null {
  return g ? h("span", { class: `dot-grade grade-${g}`, title: `Last: ${GRADE_LABEL[g] ?? g}` }) : null;
}

export function capitalize(s: string): string {
  return s.charAt(0).toUpperCase() + s.slice(1);
}

export function barsLabel(spec: string): string {
  return spec === "all" ? "Whole piece" : `Bars ${spec.replace("-", "–")}`;
}

export function credit(text: string | null | undefined): Node[] {
  return text ? [h("p", { class: "credit muted" }, text)] : [];
}

let holdTimer = 0;

export function stopHold() {
  clearTimeout(holdTimer);
  clearInterval(holdTimer);
  holdTimer = 0;
}

window.addEventListener("pointerup", stopHold);

window.addEventListener("pointercancel", stopHold);

window.addEventListener("blur", stopHold);

/** A button that acts when pressed and repeats while held. */
export function holdButton(text: string, label: string, act: () => void): HTMLButtonElement {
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

/** A choice among a few options, as a row (or a column) of buttons. It
 * shows the choice itself, so the buttons stay as they are. */
export function segmented(label: string, options: [string, string][], value: string, onchange: (v: string) => void, column = false): HTMLElement {
  const buttons = options.map(([v, text]) =>
    h(
      "button",
      {
        role: "radio",
        "aria-checked": String(v === value),
        onclick: () => {
          if (v === value) return;
          value = v;
          buttons.forEach((b, i) => b.setAttribute("aria-checked", String(options[i][0] === v)));
          onchange(v);
        },
      },
      text,
    ),
  );
  return h("div", { class: `segmented${column ? " column" : ""}`, role: "radiogroup", "aria-label": label }, ...buttons);
}
