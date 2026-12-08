// The tempo of a take along the score, and how far each onset fell from a
// steady pulse: two small charts stacked on one time axis.

import { fmtPosition, pct, type OffsetPoint, type TempoView } from "./report";

const NS = "http://www.w3.org/2000/svg";
type Attrs = Record<string, string | number>;

function s<K extends keyof SVGElementTagNameMap>(tag: K, attrs: Attrs = {}, ...children: (Node | string)[]): SVGElementTagNameMap[K] {
  const el = document.createElementNS(NS, tag);
  for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, String(v));
  el.append(...children);
  return el;
}

const W = 360;
const LEFT = 36;
const RIGHT = 10;
const TEMPO = { top: 18, bottom: 80 };
const EVEN = { top: 108, bottom: 168 };
const AXIS = 184;
const H = 192;

/** A dot of the evenness chart under the player's finger. */
const HIT = 9;

export function offText(p: OffsetPoint): string {
  if (p.off === 0) return `${fmtPosition(p.position)}: on the pulse`;
  return `${fmtPosition(p.position)}: ${pct(Math.abs(p.off))} of a quarter note ${p.off > 0 ? "late" : "early"}`;
}

/** Both charts in one SVG; tapping an onset calls `onPick` with it. */
export function tempoChart(v: TempoView, onPick: (p: OffsetPoint) => void): SVGSVGElement {
  const [q0, q1] = v.span;
  const x = (q: number) => LEFT + ((q - q0) / Math.max(q1 - q0, 1e-9)) * (W - LEFT - RIGHT);

  const bpms = v.runs.flat().map((p) => p.bpm);
  let lo = Math.min(v.targetBpm, ...bpms);
  let hi = Math.max(v.targetBpm, ...bpms);
  const pad = Math.max((hi - lo) * 0.15, 4);
  lo = Math.floor(lo - pad);
  hi = Math.ceil(hi + pad);
  const yT = (bpm: number) => TEMPO.bottom - ((bpm - lo) / (hi - lo)) * (TEMPO.bottom - TEMPO.top);

  const band = v.band ?? 0;
  const reach = Math.max(band * 1.6, ...v.offsets.map((p) => Math.abs(p.off) * 1.2), 0.02);
  const mid = (EVEN.top + EVEN.bottom) / 2;
  const yE = (off: number) => mid - (off / reach) * ((EVEN.bottom - EVEN.top) / 2);

  const svg = s("svg", {
    class: "tempo-chart",
    viewBox: `0 0 ${W} ${H}`,
    // A group, not an image: the onsets inside can be reached and pressed.
    role: "group",
    "aria-label": `Tempo along the take against the ${v.targetBpm.toFixed(0)} bpm target, and each onset's distance from a steady pulse`,
  });

  // Bars: faint lines through both charts, a few labels below.
  const minGap = 22;
  let lastLabel = -Infinity;
  for (const b of v.bars) {
    const bx = x(b.q);
    svg.append(
      s("line", { class: "grid", x1: bx, x2: bx, y1: TEMPO.top, y2: TEMPO.bottom }),
      s("line", { class: "grid", x1: bx, x2: bx, y1: EVEN.top, y2: EVEN.bottom }),
    );
    if (bx - lastLabel >= minGap) {
      svg.append(s("text", { class: "tick", x: bx, y: AXIS, "text-anchor": "middle" }, b.label));
      lastLabel = bx;
    }
  }
  svg.append(s("text", { class: "tick", x: LEFT - 6, y: AXIS, "text-anchor": "end" }, "bar"));

  // Tempo: the target on the axis, the range around it where it fits.
  const tLabel = (bpm: number) => s("text", { class: "tick", x: LEFT - 6, y: yT(bpm) + 3.5, "text-anchor": "end" }, String(bpm));
  const yTarget = yT(v.targetBpm);
  svg.append(
    s("text", { class: "title", x: 0, y: TEMPO.top - 7 }, "Tempo (bpm), dashed: target"),
    s("line", { class: "target", x1: LEFT, x2: W - RIGHT, y1: yTarget, y2: yTarget }),
    s("text", { class: "tick target-label", x: LEFT - 6, y: yTarget + 3.5, "text-anchor": "end" }, v.targetBpm.toFixed(0)),
  );
  for (const bpm of [hi, lo]) if (Math.abs(yT(bpm) - yTarget) >= 12) svg.append(tLabel(bpm));
  for (const run of v.runs) {
    if (run.length === 1) {
      svg.append(s("circle", { class: "tempo-dot", cx: x(run[0].q), cy: yT(run[0].bpm), r: 2.5 }));
      continue;
    }
    const pts = run.map((p) => `${x(p.q).toFixed(1)},${yT(p.bpm).toFixed(1)}`).join(" ");
    svg.append(s("polyline", { class: "tempo-line", points: pts }));
  }

  // Evenness: up is late, down is early. The band is the average Easy allows,
  // so single onsets may leave it.
  svg.append(s("text", { class: "title", x: 0, y: EVEN.top - 7 }, `Off the pulse (up late, down early)${band > 0 ? `; shaded: Easy average ≤ ${pct(band)}` : ""}`));
  if (band > 0) {
    svg.append(
      s("rect", { class: "band", x: LEFT, y: yE(band), width: W - LEFT - RIGHT, height: yE(-band) - yE(band) }),
      s("text", { class: "tick", x: LEFT - 6, y: yE(band) + 3.5, "text-anchor": "end" }, `+${pct(band)}`),
      s("text", { class: "tick", x: LEFT - 6, y: yE(-band) + 3.5, "text-anchor": "end" }, `−${pct(band)}`),
    );
  }
  svg.append(s("line", { class: "zero", x1: LEFT, x2: W - RIGHT, y1: mid, y2: mid }));
  for (const p of v.offsets) {
    const cx = x(p.q);
    const cy = yE(p.off);
    const out = band > 0 && Math.abs(p.off) > band;
    const g = s("g", { class: `onset${out ? " out" : ""}${p === v.worst ? " worst" : ""}`, "data-group": p.group });
    if (p === v.worst) g.append(s("circle", { class: "ring", cx, cy, r: 6.5 }));
    g.append(s("circle", { class: "dot", cx, cy, r: 3.5 }), s("circle", { class: "hit", cx, cy, r: HIT }, s("title", {}, offText(p))));
    if (p.noteId !== null) {
      g.setAttribute("tabindex", "0");
      g.setAttribute("role", "button");
      g.setAttribute("aria-label", `${offText(p)}; show it on the score`);
      g.addEventListener("click", () => onPick(p));
      g.addEventListener("keydown", (ev) => {
        if (ev.key !== "Enter" && ev.key !== " ") return;
        ev.preventDefault();
        onPick(p);
      });
    }
    svg.append(g);
  }
  return svg;
}
