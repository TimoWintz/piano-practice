// An 88-key piano drawn along the bottom of the window in keyboard mode.
// The keys the computer keyboard reaches are tinted and carry the letter
// that plays them; sounding keys light up; the mouse plays too.

export const LOWEST = 21; // A0
export const HIGHEST = 108; // C8

export function isBlack(pitch: number): boolean {
  return [1, 3, 6, 8, 10].includes(pitch % 12);
}

/** Left edge and width of a key, in percent of the keyboard's width. */
export function keyBox(pitch: number): { left: number; width: number } {
  const whites = whiteCount(LOWEST, HIGHEST);
  const w = 100 / whites;
  const before = whiteCount(LOWEST, pitch - 1);
  if (!isBlack(pitch)) return { left: before * w, width: w };
  const bw = w * 0.6;
  return { left: before * w - bw / 2, width: bw };
}

function whiteCount(from: number, to: number): number {
  let n = 0;
  for (let p = from; p <= to; p++) if (!isBlack(p)) n++;
  return n;
}

export interface PianoHandlers {
  down(pitch: number): void;
  up(pitch: number): void;
}

export class PianoView {
  private keys = new Map<number, HTMLElement>();
  private mouse: number | null = null;

  constructor(
    el: HTMLElement,
    private handlers: PianoHandlers,
  ) {
    const keys = document.createElement("div");
    keys.className = "piano-keys";
    // White keys first, so the black ones are drawn over them.
    const order = [];
    for (let p = LOWEST; p <= HIGHEST; p++) if (!isBlack(p)) order.push(p);
    for (let p = LOWEST; p <= HIGHEST; p++) if (isBlack(p)) order.push(p);
    for (const p of order) {
      const k = document.createElement("div");
      const box = keyBox(p);
      k.className = isBlack(p) ? "pkey black" : "pkey white";
      k.style.left = `${box.left}%`;
      k.style.width = `${box.width}%`;
      k.dataset.pitch = String(p);
      k.addEventListener("pointerdown", (e) => {
        e.preventDefault();
        this.mouseTo(p);
      });
      k.addEventListener("pointerenter", (e) => {
        if (this.mouse !== null && e.buttons & 1) this.mouseTo(p);
      });
      keys.append(k);
      this.keys.set(p, k);
    }
    window.addEventListener("pointerup", () => this.mouseTo(null));
    window.addEventListener("blur", () => this.mouseTo(null));
    el.append(keys);
  }

  private mouseTo(p: number | null) {
    if (this.mouse === p) return;
    if (this.mouse !== null) this.handlers.up(this.mouse);
    this.mouse = p;
    if (p !== null) this.handlers.down(p);
  }

  /**
   * Show which keys the computer keyboard reaches and their letters.
   * `labels` gives, for a pitch, the letters that play it (none if out of reach).
   */
  setLabels(labels: (pitch: number) => string[]) {
    for (const [p, k] of this.keys) {
      const l = labels(p);
      k.classList.toggle("reach", l.length > 0);
      const text = l.join("\n");
      const c = p % 12 === 0 ? `C${p / 12 - 1}` : "";
      const key = `${text}|${c}`;
      if (k.dataset.shown === key) continue;
      k.dataset.shown = key;
      k.replaceChildren();
      if (text) {
        const s = document.createElement("span");
        s.className = "letter";
        s.textContent = text;
        k.append(s);
      }
      if (c) {
        const s = document.createElement("span");
        s.className = "octave";
        s.textContent = c;
        k.append(s);
      }
    }
  }

  setDown(pitch: number, down: boolean) {
    this.keys.get(pitch)?.classList.toggle("down", down);
  }
}
