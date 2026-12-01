// A virtual piano on the computer keyboard, to try a take without a MIDI
// piano. Keys are found by their place on the keyboard (KeyboardEvent.code),
// so the layout does not matter: on QWERTY, Z…/ are the white keys from C
// with S, D, G, H, J, L, ; above them as black keys, and Q…P continue an
// octave higher with the number row as black keys. On AZERTY the same
// places read W…! and A…P.

/** Key places of the lower and upper rows, from C up to the E a tenth above. */
const LOWER = ["KeyZ", "KeyS", "KeyX", "KeyD", "KeyC", "KeyV", "KeyG", "KeyB", "KeyH", "KeyN", "KeyJ", "KeyM", "Comma", "KeyL", "Period", "Semicolon", "Slash"];
const UPPER = ["KeyQ", "Digit2", "KeyW", "Digit3", "KeyE", "KeyR", "Digit5", "KeyT", "Digit6", "KeyY", "Digit7", "KeyU", "KeyI", "Digit9", "KeyO", "Digit0", "KeyP"];

/** Semitones covered by the keys, lowest to highest. */
export const SPAN = 28;
export const VELOCITY = 80;

const OFFSET = new Map<string, number>([...LOWER.map((c, i) => [c, i] as const), ...UPPER.map((c, i) => [c, 12 + i] as const)]);

export function keyOffset(code: string): number | null {
  return OFFSET.get(code) ?? null;
}

/** The key places that play `offset` semitones above the lowest key. */
export function codesAt(offset: number): string[] {
  return [...OFFSET].filter(([, o]) => o === offset).map(([c]) => c);
}

const NAMES = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

export function pitchName(p: number): string {
  return `${NAMES[p % 12]}${Math.floor(p / 12) - 1}`;
}

/** The lowest C that puts the segment's lowest note on the keys. */
export function baseFor(range: [number, number] | null | undefined): number {
  if (!range) return 48;
  return Math.min(96, Math.max(12, Math.floor(range[0] / 12) * 12));
}

/** Turns key presses and releases into MIDI messages. */
export class VirtualPiano {
  /** Pitch of the lowest key (always a C). */
  base: number;
  private held = new Map<string, number>();

  constructor(range: [number, number] | null | undefined) {
    this.base = baseFor(range);
  }

  /** A key went down: the note-on, or null if it is not a note or already held. */
  down(code: string): number[] | null {
    const off = keyOffset(code);
    if (off === null || this.held.has(code)) return null;
    const p = this.base + off;
    this.held.set(code, p);
    return [0x90, p, VELOCITY];
  }

  /** A key went up: the note-off of what it started. */
  up(code: string): number[] | null {
    const p = this.held.get(code);
    if (p === undefined) return null;
    this.held.delete(code);
    return [0x80, p, 0];
  }

  /** Note-offs for every key still down (the window lost focus). */
  releaseAll(): number[][] {
    const out = [...this.held.values()].map((p) => [0x80, p, 0]);
    this.held.clear();
    return out;
  }

  /** Move the keys by whole octaves; returns whether they moved. */
  shift(octaves: number): boolean {
    const base = this.base + 12 * octaves;
    if (base < 12 || base + SPAN > 127) return false;
    this.base = base;
    return true;
  }

  range(): string {
    return `${pitchName(this.base)}–${pitchName(this.base + SPAN)}`;
  }
}

const FALLBACK_LABEL: Record<string, string> = { Comma: ",", Period: ".", Semicolon: ";", Slash: "/" };

/** What each key place prints, from the layout when the browser knows it. */
export async function keyLabels(): Promise<(code: string) => string> {
  const fallback = (code: string) => FALLBACK_LABEL[code] ?? code.replace(/^(Key|Digit)/, "");
  try {
    const kb = (navigator as Navigator & { keyboard?: { getLayoutMap(): Promise<Map<string, string>> } }).keyboard;
    const map = kb ? await kb.getLayoutMap() : null;
    if (map) return (code) => (map.get(code) ?? fallback(code)).toUpperCase();
  } catch {
    // Not offered (WebKit) or refused: the QWERTY names stand in.
  }
  return fallback;
}

/** The two rows as text, black keys above white ones, for the hint. */
export function diagram(label: (code: string) => string): string[] {
  const lines: string[] = [];
  for (const row of [LOWER, UPPER]) {
    let top = " ";
    let bottom = "";
    row.forEach((code, i) => {
      if ([1, 3, 6, 8, 10].includes(i % 12)) {
        top += label(code) + " ";
      } else {
        if (i > 0 && ![1, 3, 6, 8, 10].includes((i - 1) % 12)) top += "  ";
        bottom += label(code) + " ";
      }
    });
    lines.push(top.trimEnd(), bottom.trimEnd());
  }
  return lines;
}
