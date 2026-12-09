// Verovio draws an accidental only where the MusicXML has an <accidental>
// element; a pitch's <alter> alone sounds but is not printed. MusicXML makes
// <accidental> optional, and some files (the starter repertoire's among them)
// leave it out everywhere, so a C sharp is drawn as a plain C. Others write
// some and leave out the rest, such as a file that writes only cautionary
// accidentals. The missing ones are worked out here, as engravers write them:
// a note shows one where its alteration differs from what the key signature,
// or an earlier note on the same line or space of the same staff in the bar,
// implies. A note continuing a tie shows none. A note that has an
// <accidental> keeps it, and it holds for the rest of the bar as any other.

const NAMES: Record<number, string> = {
  [-2]: "flat-flat",
  [-1]: "flat",
  0: "natural",
  1: "sharp",
  2: "double-sharp",
};

const SHARPS = "FCGDAEB";

/** The alteration a key signature of `fifths` gives to `step`. */
export function keyAlter(step: string, fifths: number): number {
  const i = SHARPS.indexOf(step);
  if (i < 0) return 0;
  if (fifths > 0) return i < fifths ? 1 : 0;
  if (fifths < 0) return 6 - i < -fifths ? -1 : 0;
  return 0;
}

// Children of <note> that come after <accidental>, in schema order.
const AFTER = new Set([
  "time-modification", "stem", "notehead", "notehead-text", "staff", "beam",
  "notations", "lyric", "play", "listen",
]);

interface Pitched {
  note: Element;
  staff: string;
  onset: number;
  order: number;
  step: string;
  octave: string;
  alter: number;
  fifths: number;
  continues: boolean;
  /** The file gives the note an <accidental> of its own. */
  written: boolean;
}

function child(el: Element, name: string): Element | null {
  for (const c of el.children) if (c.localName === name) return c;
  return null;
}

function num(el: Element | null): number {
  return el ? Number(el.textContent?.trim()) || 0 : 0;
}

/** The MusicXML with an <accidental> on every note that needs one. */
export function withAccidentals(xml: string): string {
  // Without an alteration or a key signature, no note needs one.
  if (!xml.includes("<alter") && !/<fifths>\s*-?[1-9]/.test(xml)) return xml;
  const doc = new DOMParser().parseFromString(xml, "application/xml");
  if (doc.getElementsByTagName("parsererror").length) return xml;
  return addAccidentals(doc) ? new XMLSerializer().serializeToString(doc) : xml;
}

/** Add an <accidental> to every note of a parsed score that needs one;
 * whether any was added. */
export function addAccidentals(doc: Document): boolean {
  if (doc.documentElement.localName !== "score-partwise") return false;
  let changed = false;
  for (const part of doc.documentElement.children) {
    if (part.localName !== "part") continue;
    // Key per staff; "" is the key of staves without one of their own.
    const keys = new Map<string, number>([["", 0]]);
    let divisions = 1;
    for (const measure of part.children) {
      if (measure.localName !== "measure") continue;
      const notes: Pitched[] = [];
      let t = 0;
      let last = 0;
      for (const el of measure.children) {
        switch (el.localName) {
          case "attributes": {
            const d = num(child(el, "divisions"));
            if (d > 0) divisions = d;
            for (const k of el.children) {
              if (k.localName !== "key" || !child(k, "fifths")) continue;
              const staff = k.getAttribute("number");
              if (!staff) keys.clear();
              keys.set(staff ?? "", num(child(k, "fifths")));
            }
            break;
          }
          case "backup":
            t -= num(child(el, "duration")) / divisions;
            break;
          case "forward":
            t += num(child(el, "duration")) / divisions;
            break;
          case "note": {
            const onset = child(el, "chord") ? last : t;
            last = onset;
            if (!child(el, "chord") && !child(el, "grace")) t += num(child(el, "duration")) / divisions;
            const pitch = child(el, "pitch");
            if (!pitch) break;
            const staff = child(el, "staff")?.textContent?.trim() ?? "1";
            const tied = [...el.children].some((c) => c.localName === "tie" && c.getAttribute("type") === "stop")
              || [...(child(el, "notations")?.children ?? [])]
                .some((c) => c.localName === "tied" && c.getAttribute("type") === "stop");
            notes.push({
              note: el,
              staff,
              onset,
              order: notes.length,
              step: child(pitch, "step")?.textContent?.trim() ?? "",
              octave: child(pitch, "octave")?.textContent?.trim() ?? "",
              alter: num(child(pitch, "alter")),
              fifths: keys.get(staff) ?? keys.get("") ?? 0,
              continues: tied,
              written: child(el, "accidental") !== null,
            });
            break;
          }
        }
      }
      // An accidental holds for the rest of the bar on its staff, in time
      // order, whatever the order of the voices in the file.
      notes.sort((a, b) => a.staff.localeCompare(b.staff) || a.onset - b.onset || a.order - b.order);
      let staff = "";
      let held = new Map<string, number>();
      for (const n of notes) {
        if (n.staff !== staff) {
          staff = n.staff;
          held = new Map();
        }
        // A tied continuation carries no accidental of its own, and when it
        // crosses a barline it does not carry the accidental to later untied
        // notes in the new bar (for a same-bar tie, the head already set `held`).
        if (n.continues) continue;
        const at = n.step + n.octave;
        const expected = held.get(at) ?? keyAlter(n.step, n.fifths);
        held.set(at, n.alter);
        if (n.written || n.alter === expected || !(n.alter in NAMES)) continue;
        const acc = doc.createElementNS(n.note.namespaceURI, "accidental");
        acc.textContent = NAMES[n.alter];
        const before = [...n.note.children].find((c) => AFTER.has(c.localName)) ?? null;
        n.note.insertBefore(acc, before);
        changed = true;
      }
    }
  }
  return changed;
}
