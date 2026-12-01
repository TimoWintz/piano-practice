// Finding the evaluator's written notes on the engraved page.
//
// MusicXML has no stable note IDs, and Verovio makes its own. A note is
// matched by its measure, staff and pitch; within one such group, notes are
// paired in time order. A note that cannot be paired is left unmatched and
// never guessed.

import type { NoteEntry } from "./types";

/** A note head as engraved. */
export interface EngravedNote {
  id: string;
  /** Measure index in document order. */
  measure: number;
  staff: number;
  pitch: number;
  /** Onset in quarter notes from the start of the score. */
  q: number;
}

export interface NoteMap {
  /** Evaluator note ID → engraved element ID. */
  toSvg: Map<number, string>;
  /** Engraved element ID → evaluator note ID. */
  toNote: Map<string, number>;
  unmatchedNotes: number[];
  unmatchedEngraved: string[];
}

function groupBy<T>(items: T[], key: (t: T) => string): Map<string, T[]> {
  const m = new Map<string, T[]>();
  for (const it of items) {
    const k = key(it);
    const list = m.get(k);
    if (list) list.push(it);
    else m.set(k, [it]);
  }
  return m;
}

export function mapNotes(table: NoteEntry[], engraved: EngravedNote[]): NoteMap {
  const map: NoteMap = {
    toSvg: new Map(),
    toNote: new Map(),
    unmatchedNotes: [],
    unmatchedEngraved: [],
  };
  const key = (m: number, s: number, p: number) => `${m}|${s}|${p}`;
  const written = groupBy(table, (n) => key(n.measure, n.staff, n.pitch));
  const drawn = groupBy(engraved, (n) => key(n.measure, n.staff, n.pitch));
  for (const [k, ws] of written) {
    const ds = drawn.get(k) ?? [];
    drawn.delete(k);
    // Stable sorts keep document order between equal onsets.
    const w = [...ws].sort((a, b) => a.onset_q - b.onset_q);
    const d = [...ds].sort((a, b) => a.q - b.q);
    const n = Math.min(w.length, d.length);
    for (let i = 0; i < n; i++) {
      map.toSvg.set(w[i].id, d[i].id);
      map.toNote.set(d[i].id, w[i].id);
    }
    for (const x of w.slice(n)) map.unmatchedNotes.push(x.id);
    for (const x of d.slice(n)) map.unmatchedEngraved.push(x.id);
  }
  for (const ds of drawn.values()) for (const x of ds) map.unmatchedEngraved.push(x.id);
  return map;
}

/** What the engraver can tell about one of its notes. */
export interface NoteQuery {
  pitch(id: string): number | undefined;
  onsetQ(id: string): number | undefined;
}

/**
 * Read the engraved notes from rendered SVG pages (rendered with
 * `svgAdditionalAttribute: ["measure@n", "staff@n"]`).
 */
export function engravedNotes(root: ParentNode, q: NoteQuery): EngravedNote[] {
  const out: EngravedNote[] = [];
  root.querySelectorAll("g.measure").forEach((m, measure) => {
    m.querySelectorAll("g.staff").forEach((s) => {
      const staff = Number(s.getAttribute("data-n"));
      s.querySelectorAll("g.note").forEach((n) => {
        const id = n.getAttribute("id");
        if (!id) return;
        const pitch = q.pitch(id);
        const onset = q.onsetQ(id);
        if (pitch === undefined || onset === undefined) return;
        out.push({ id, measure, staff, pitch, q: onset });
      });
    });
  });
  return out;
}

/** Adapter for a Verovio toolkit after `renderToTimemap()`. */
export function verovioQuery(tk: {
  getMIDIValuesForElement(id: string): { pitch?: number };
  getTimesForElement(id: string): { qfracOn?: unknown };
}): NoteQuery {
  return {
    pitch(id) {
      const p = tk.getMIDIValuesForElement(id).pitch;
      return typeof p === "number" ? p : undefined;
    },
    onsetQ(id) {
      // One [numerator, denominator] per time the note sounds (its type
      // declaration says a single fraction; 6.4.1 returns a list).
      let f = tk.getTimesForElement(id).qfracOn;
      if (Array.isArray(f) && Array.isArray(f[0])) f = f[0];
      return Array.isArray(f) && typeof f[0] === "number" && f[1] ? f[0] / f[1] : undefined;
    },
  };
}
