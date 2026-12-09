// Finding the evaluator's written notes on the engraved page.
//
// MusicXML has no note ids of its own, and Verovio makes up its own for
// notes without one. Before engraving, each <note> element is given one
// from its place among all of the document's <note> elements, the index the
// score reader records for it (NoteEntry.element); Verovio keeps it on the
// note it draws. So a note is found exactly: grace notes, chords, unisons
// and notes drawn on the other staff cannot be mistaken for one another.

import { addAccidentals } from "./accidentals";
import type { NoteEntry } from "./types";

/** The id the drawing of a `<note>` element carries. */
export function elementId(element: number): string {
  return `wn-${element}`;
}

/** Give every `<note>` element of a parsed score its id: the score reader
 * counts the notes of each part's measures, parts in document order. */
export function tagNotes(doc: Document) {
  let n = 0;
  for (const part of doc.documentElement.children) {
    if (part.localName !== "part") continue;
    for (const measure of part.children) {
      if (measure.localName !== "measure") continue;
      for (const el of measure.children) {
        if (el.localName === "note") el.setAttribute("id", elementId(n++));
      }
    }
  }
}

/** The MusicXML to engrave: notes tagged with their ids, and an
 * <accidental> on every note that needs one. */
export function engravable(xml: string): string {
  const doc = new DOMParser().parseFromString(xml, "application/xml");
  if (doc.getElementsByTagName("parsererror").length || doc.documentElement.localName !== "score-partwise") return xml;
  tagNotes(doc);
  addAccidentals(doc);
  return new XMLSerializer().serializeToString(doc);
}

export interface NoteMap {
  /** Evaluator note ID → engraved element ID. */
  toSvg: Map<number, string>;
  /** Engraved element ID → evaluator note ID. */
  toNote: Map<string, number>;
  /** Notes of the table not drawn. */
  unmatchedNotes: number[];
  /** Notes drawn that the table does not have (grace notes, which are not
   * played for a grade, among them). */
  unmatchedEngraved: string[];
}

/** Pair the note table with the notes engraved under `root`, from
 * MusicXML prepared with `engravable`. */
export function mapNotes(table: NoteEntry[], root: ParentNode): NoteMap {
  const drawn = new Set<string>();
  root.querySelectorAll("g.note").forEach((g) => {
    if (g.id) drawn.add(g.id);
  });
  const map: NoteMap = { toSvg: new Map(), toNote: new Map(), unmatchedNotes: [], unmatchedEngraved: [] };
  for (const n of table) {
    const id = elementId(n.element);
    if (!drawn.delete(id)) {
      map.unmatchedNotes.push(n.id);
      continue;
    }
    map.toSvg.set(n.id, id);
    map.toNote.set(id, n.id);
  }
  map.unmatchedEngraved = [...drawn];
  return map;
}
