// A take, from Record to the report: asking the backend for it, the strip
// above the score while it runs (updated in place, never redrawn), and the
// capture events that move it on.

import { sessionTakeOptions } from "./auto";
import { h } from "./dom";
import { flashWrongKey, releaseKeys, showExpectedKeys, windowSound } from "./keyboard";
import { type Phase, type Recording, canRecord, capture } from "./phase";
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
 * the count-in or the bar being played, and Stop. Made once per take;
 * after that `updateRecording` changes only what changed, so Stop stays
 * under the pointer and the count is announced once per beat. */
let strip: {
  root: HTMLElement;
  clock: HTMLElement;
  notes: HTMLElement;
  counter: HTMLElement;
  notices: HTMLElement;
  /** What the counter and the notices show now. */
  shown: { counter: string; notices: number };
} | null = null;

export function recordingPanel(p: Recording): Node[] {
  const clock = h("span");
  const notes = h("span", { class: "muted" });
  const counter = h("div", { class: "count", "aria-live": "assertive" });
  const notices = h("div", { class: "notices" });
  const root = h("div", { class: "recbar" }, h("div", { class: "rec-line" }, h("span", { class: "rec-dot" }), clock, notes), counter, stopButton());
  strip = { root, clock, notes, counter, notices, shown: { counter: "", notices: 0 } };
  updateRecording(p);
  return [root, notices];
}

/** Show the take as it is now on the strip; false if the panel no longer
 * has the strip, to be drawn anew. */
export function updateRecording(p: Recording): boolean {
  if (!strip?.root.isConnected) return false;
  const secs = Math.floor((Date.now() - p.since) / 1000);
  setText(strip.clock, `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, "0")}`);
  setText(strip.notes, `${p.notes} note${p.notes === 1 ? "" : "s"}`);
  const key = JSON.stringify([p.playing, p.count, p.bar, p.wait]);
  if (key !== strip.shown.counter) {
    strip.counter.replaceChildren(...counterOf(p));
    strip.shown.counter = key;
  }
  for (const n of p.notices.slice(strip.shown.notices)) strip.notices.append(h("p", { class: "notice" }, n));
  strip.shown.notices = p.notices.length;
  return true;
}

function setText(el: HTMLElement, text: string) {
  if (el.textContent !== text) el.textContent = text;
}

/** The beats of the count-in bar, the bar being played, or what to do. */
function counterOf(p: Recording): Node[] {
  const v = state.view!;
  if (!p.playing && p.count) {
    const per = v.cue.beats_per_bar;
    const barStart = p.count.i - (p.count.n - 1);
    const out: Node[] = [];
    for (let k = 0; k < per; k++) {
      const i = barStart + k;
      if (i < 0 || i >= p.count.of) continue;
      out.push(h("span", { class: i === p.count.i ? "beat now" : i < p.count.i ? "beat past" : "beat" }, String(k + 1)));
    }
    return out;
  }
  if (!p.playing) return [h("span", { class: "wait" }, "Get ready")];
  if (p.bar === null || !v.cue.bars[p.bar]) return [h("span", { class: "play" }, "Play")];
  const bars = v.cue.bars;
  const at = p.bar;
  const b = bars[at];
  const repeated = bars.some((o) => o.measure === b.measure && o.pass !== b.pass);
  // In wait mode, how far through the segment's notes and chords.
  const where = p.wait
    ? p.wait.index >= p.wait.of
      ? "played through"
      : `wait · ${p.wait.index + 1} of ${p.wait.of}`
    : `${at + 1} of ${bars.length}`;
  return [
    h(
      "div",
      { class: "bar-now" },
      h("span", { class: "bar-label" }, `Bar ${b.bar}`),
      h(
        "span",
        { class: "bar-side" },
        h("span", { class: "bar-of" }, [repeated ? `pass ${b.pass}` : null, where].filter(Boolean).join(" · ")),
        h("span", { class: "bar-track" }, ...bars.map((_, i) => h("span", { class: i === at ? "now" : i < at ? "past" : "" }))),
      ),
    ),
  ];
}

export async function startTake() {
  const v = state.view;
  if (!v || !canRecord(state.phase)) return;
  const s = state.settings;
  // In a session, the step's cold, metronome and wait mode; else the
  // take options'.
  const session = sessionTakeOptions();
  const o = session ?? { cold: s.cold && !s.wait, metronome: s.metronome && !s.wait, wait: s.wait };
  // The session's step being played, which its top bar names until the next.
  if (session) state.playedStep = state.session?.step ?? null;
  score.setResults([], []);
  takeAsked = false;
  setPhase({ kind: "starting" });
  if (s.keyboard) {
    // Notes held from before the take are not part of it.
    releaseKeys();
    state.keyTake = true;
  }
  // Record (a click or Space) is a gesture, which lets audio start.
  if (s.keyboard || s.microphone) synth.start();
  // The score is engraved large before the count-in, not during it.
  await score.setLarge(true);
  // Stopped (Space) before it started.
  if ((state.phase as Phase).kind !== "starting") return;
  takeAsked = true;
  try {
    await state.api.startTake({
      segment: v.segment_id,
      keyboard: s.keyboard,
      microphone: s.microphone,
      microphone_name: s.microphoneName,
      // Wait mode is guidance: never a cold attempt.
      cold: o.cold && !o.wait,
      tempo: state.tempo,
      // Wait mode has no count-in, metronome or silence timeout.
      count_in: o.wait ? 0 : s.countIn,
      port: s.port,
      click_port: s.clickPort,
      click: s.click,
      metronome: o.metronome && !o.wait,
      silence: 4,
      seconds: null,
      stop_at_end: true,
      wait: o.wait,
    });
  } catch (e) {
    setPhase({ kind: "ready" });
    fail(e);
  }
}

export function onCaptureEvent(e: CaptureEvent) {
  const before = state.phase;
  // The count-in and the metronome, when the window sounds the notes, or
  // when a microphone listens: clicks it does not take for notes.
  const listening = state.settings.microphone;
  if ((before.kind === "starting" || before.kind === "recording") && (listening || (state.keyTake && windowSound())) && state.settings.click !== "off") {
    const click = (n: number) => synth.click(n === 1, listening);
    if (e.event === "count" || e.event === "tick") click(e.n);
    // Without the metronome the count-in ends unheard, matching MIDI capture.
    else if (e.event === "play" && (sessionTakeOptions()?.metronome ?? state.settings.metronome) && e.beat != null) click(e.beat);
  }
  if (before.kind === "starting" || before.kind === "recording") showWait(e);
  const next = capture(before, e, Date.now());
  if (next === before) return;
  if (e.event === "bar" && next.kind === "recording") score.setNow(e.measure);
  setPhase(next);
}

/** Wait mode on the score and the drawn piano: the notes waited for, and a
 * wrong key flashing red. Nothing fails or starts again. */
function showWait(e: CaptureEvent) {
  if (e.event === "wait_for") {
    score.setExpected(
      e.notes,
      e.notes.filter((_, i) => e.heard.includes(e.pitches[i])),
    );
    showExpectedKeys(e.pitches.filter((p) => !e.heard.includes(p)));
  } else if (e.event === "wrong_key") {
    score.flashWrong();
    flashWrongKey(e.pitch);
  } else if (e.event === "completed") {
    clearWait();
  }
}

/** The take is over: nothing is waited for. */
export function clearWait() {
  score.setExpected([]);
  showExpectedKeys([]);
}

export function onSaved(s: Saved) {
  void showReport(s.take_id, s);
}
