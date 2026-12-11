// An 88-key piano drawn along the bottom of the window in keyboard mode.
// The keys the computer keyboard reaches are tinted and carry the letter
// that plays them; sounding keys light up. Fingers (several at once) and
// the mouse play too, and slide from key to key.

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
  /** The key each finger (or the mouse) is on, by pointer. */
  private pointers = new Map<number, number>();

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
      keys.append(k);
      this.keys.set(p, k);
    }
    keys.addEventListener("pointerdown", (e) => {
      if (e.pointerType === "mouse" && e.button !== 0) return;
      e.preventDefault();
      // A touch is captured by the key it starts on; release it so the
      // finger can slide onto the next key.
      const t = e.target as Element;
      if (t.hasPointerCapture?.(e.pointerId)) t.releasePointerCapture(e.pointerId);
      this.move(e.pointerId, pitchOf(e.target));
    });
    keys.addEventListener("pointermove", (e) => {
      if (!this.pointers.has(e.pointerId)) return;
      const under = document.elementFromPoint(e.clientX, e.clientY);
      // Off the keys, the note goes on sounding until the finger lifts or
      // finds another key.
      const p = under && keys.contains(under) ? pitchOf(under) : null;
      if (p !== null) this.move(e.pointerId, p);
    });
    keys.addEventListener("contextmenu", (e) => e.preventDefault());
    const lift = (e: PointerEvent) => this.move(e.pointerId, null);
    window.addEventListener("pointerup", lift);
    window.addEventListener("pointercancel", lift);
    window.addEventListener("blur", () => {
      for (const id of [...this.pointers.keys()]) this.move(id, null);
    });
    el.append(keys);
  }

  /** Put a pointer on a key, or lift it. A key sounds while any pointer
   * is on it. */
  private move(pointer: number, p: number | null) {
    const was = this.pointers.get(pointer) ?? null;
    if (was === p) return;
    if (p === null) this.pointers.delete(pointer);
    else this.pointers.set(pointer, p);
    const held = new Set(this.pointers.values());
    if (was !== null && !held.has(was)) this.handlers.up(was);
    if (p !== null && ![...this.pointers].some(([id, q]) => id !== pointer && q === p)) this.handlers.down(p);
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

  /** In wait mode, mark the keys the score waits for; none clears them. */
  setExpected(pitches: number[]) {
    for (const [p, k] of this.keys) k.classList.toggle("expected", pitches.includes(p));
  }

  /** A wrong key in wait mode, briefly red. */
  flashWrong(pitch: number) {
    const k = this.keys.get(pitch);
    if (!k) return;
    k.classList.remove("wrong");
    // Restart the animation.
    void k.offsetWidth;
    k.classList.add("wrong");
    window.setTimeout(() => k.classList.remove("wrong"), 450);
  }
}

function pitchOf(target: EventTarget | null): number | null {
  const k = (target as Element | null)?.closest?.<HTMLElement>(".pkey");
  return k ? Number(k.dataset.pitch) : null;
}
