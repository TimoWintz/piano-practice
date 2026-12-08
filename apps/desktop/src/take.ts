// A take, from Record to the report: asking the backend for it, the strip
// above the score while it runs (updated in place, never redrawn), and the
// capture events that move it on.

import { h } from "./dom";
import { releaseKeys, windowSound } from "./keyboard";
import { renderPanel } from "./panel";
import type { Phase } from "./phase";
import { showReport } from "./review";
import { fail, score, setPhase, state, synth } from "./state";
import type { CaptureEvent, Saved } from "./types";

/** The take has been asked of the backend (startTake has called it). */
let takeAsked = false;

/** Stop (or Space) during a take. Before the take is asked for, while the
 * score is still being engraved large, there is nothing to stop yet: go
 * back instead, and startTake sees it and does not ask. */
export function stopTake() {
  if (state.phase.kind === "starting" && !takeAsked) {
    setPhase({ kind: "ready" });
    return;
  }
  void state.api.stopTake();
}

export function stopButton(): HTMLElement {
  return h("button", { class: "stop", onclick: stopTake, title: "Space" }, h("span", { class: "square" }), "Stop");
}

/** During a take, a strip above the score: how long and how many notes,
 * the count-in or the bar being played, and Stop. */
export function recordingPanel(p: Extract<Phase, { kind: "recording" }>): Node[] {
  const v = state.view!;
  const counter = h("div", { class: "count", "aria-live": "assertive" });
  if (!p.playing && p.count) {
    const per = v.cue.beats_per_bar;
    const barStart = p.count.i - (p.count.n - 1);
    for (let k = 0; k < per; k++) {
      const i = barStart + k;
      if (i < 0 || i >= p.count.of) continue;
      counter.append(h("span", { class: i === p.count.i ? "beat now" : i < p.count.i ? "beat past" : "beat" }, String(k + 1)));
    }
  } else if (!p.playing) {
    counter.append(h("span", { class: "wait" }, "Get ready"));
  } else if (p.bar !== null && v.cue.bars[p.bar]) {
    const bars = v.cue.bars;
    const b = bars[p.bar];
    const repeated = bars.some((o) => o.measure === b.measure && o.pass !== b.pass);
    counter.append(
      h(
        "div",
        { class: "bar-now" },
        h("span", { class: "bar-label" }, `Bar ${b.bar}`),
        h(
          "span",
          { class: "bar-side" },
          h("span", { class: "bar-of" }, [repeated ? `pass ${b.pass}` : null, `${p.bar + 1} of ${bars.length}`].filter(Boolean).join(" · ")),
          h("span", { class: "bar-track" }, ...bars.map((_, i) => h("span", { class: i === p.bar ? "now" : i < p.bar! ? "past" : "" }))),
        ),
      ),
    );
  } else {
    counter.append(h("span", { class: "play" }, "Play"));
  }
  const secs = Math.floor((Date.now() - p.since) / 1000);
  return [
    h(
      "div",
      { class: "recbar" },
      h(
        "div",
        { class: "rec-line" },
        h("span", { class: "rec-dot" }),
        h("span", {}, `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, "0")}`),
        h("span", { class: "muted" }, `${p.notes} note${p.notes === 1 ? "" : "s"}`),
      ),
      counter,
      stopButton(),
    ),
    ...p.notices.map((n) => h("p", { class: "notice" }, n)),
  ];
}

export async function startTake() {
  const v = state.view;
  if (!v || state.phase.kind !== "ready" && state.phase.kind !== "report") return;
  const s = state.settings;
  score.setResults([], []);
  takeAsked = false;
  setPhase({ kind: "starting" });
  if (s.keyboard) {
    // Notes held from before the take are not part of it.
    releaseKeys();
    state.keyTake = true;
    // Record (a click or Space) is a gesture, which lets audio start.
    synth.start();
  }
  // The score is engraved large before the count-in, not during it.
  await score.setLarge(true);
  // Stopped (Space) before it started.
  if ((state.phase as Phase).kind !== "starting") return;
  takeAsked = true;
  try {
    await state.api.startTake({
      segment: v.segment_id,
      keyboard: s.keyboard,
      cold: s.cold,
      tempo: state.tempo,
      count_in: s.countIn,
      port: s.port,
      click_port: s.clickPort,
      click: s.click,
      metronome: s.metronome,
      silence: 4,
      seconds: null,
      stop_at_end: true,
    });
  } catch (e) {
    setPhase({ kind: "ready" });
    fail(e);
  }
}

export function onCaptureEvent(e: CaptureEvent) {
  let p = state.phase;
  if (p.kind === "starting") {
    p = { kind: "recording", count: null, playing: false, bar: null, notes: 0, since: Date.now(), notices: [] };
    setPhase(p);
  }
  if (p.kind === "saving") {
    if (e.event === "echoes_removed") {
      p.notices.push(`${e.count} clicks echoed back by the piano were left out.`);
      renderPanel();
    } else if (e.event === "capture_failed") {
      p.notices.push(`Capture failed: ${e.reason}`);
      renderPanel();
    }
    return;
  }
  if (p.kind !== "recording") return;
  if (state.keyTake && windowSound() && state.settings.click !== "off") {
    if (e.event === "count" || e.event === "tick") synth.click(e.n === 1);
    // Without the metronome the count-in ends unheard, matching MIDI capture.
    else if (e.event === "play" && state.settings.metronome && e.beat != null) synth.click(e.beat === 1);
  }
  switch (e.event) {
    case "count":
      p.count = { n: e.n, i: e.i, of: e.of };
      break;
    case "play":
    case "ready":
      p.playing = true;
      break;
    case "bar":
      p.playing = true;
      p.bar = e.index;
      score.setNow(e.measure);
      break;
    case "end":
      setPhase({ kind: "saving", notices: p.notices });
      return;
    case "note":
      p.notes = e.count;
      break;
    case "no_click_output":
      p.notices.push(`No clicks: ${e.reason}. Count on screen.`);
      break;
    case "echoes_removed":
      p.notices.push(`${e.count} clicks echoed back by the piano were left out.`);
      break;
    case "capture_failed":
      p.notices.push(`Capture failed: ${e.reason}`);
      break;
    default:
      return;
  }
  renderPanel();
}

export function onSaved(s: Saved) {
  void showReport(s.take_id, s);
}
