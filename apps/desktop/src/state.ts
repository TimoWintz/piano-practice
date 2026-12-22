// What the window shows: one state object, the score pane, and setPhase
// and setScreen, through which every change of phase or screen goes.

import type { Backend } from "./api";
import { renderAuto } from "./auto";
import { loadFilter } from "./catalogue";
import { $, h } from "./dom";
import { VirtualPiano } from "./keys";
import { renderLibrary } from "./library";
import { renderPanel } from "./panel";
import { type Phase, type Screen, isFocus } from "./phase";
import { renderTopbar } from "./practice";
import { ScoreView } from "./score";
import { loadSettings, storageGet } from "./storage";
import { Synth } from "./synth";
import { clearWait, updateRecording } from "./take";
import type { Home, Library, Ports, Profiles, SegmentView, SessionView, StepView, TakeSummary } from "./types";

export const state = {
  api: null as unknown as Backend,
  library: null as Library | null,
  /** What the library shows, and in what order; kept between runs. */
  filter: loadFilter(storageGet("libraryView")),
  /** The library's pieces that match the filter, in its order: indices into
   * library.pieces, as the backend arranged them. */
  shown: [] as number[],
  /** The library's level, tag and order controls are shown. */
  filtersOpen: false,
  /** Auto schedule (the planner picks) or Free play (the player does). */
  mode: "auto" as "auto" | "free",
  /** Auto schedule's home: repertoire health and weekly minutes. */
  home: null as Home | null,
  /** The Auto-schedule session under way, as last sent, and when (for
   * its clock). */
  session: null as SessionView | null,
  sessionAt: 0,
  /** The minutes picked for the next session; kept between runs. */
  budget: Number(storageGet("budget") ?? 15) || 15,
  /** The step's wait mode, as the planner suggested it or the player
   * switched it, and its metronome, off unless the player switched it on,
   * for the step they were set for. */
  stepOpts: null as { key: string; metronome: boolean; wait: boolean } | null,
  /** The session's step last recorded: what the top bar names during its
   * take and report. */
  playedStep: null as StepView | null,
  /** A session request is on its way: its buttons wait. */
  sessionBusy: false,
  screen: "auto" as Screen,
  view: null as SegmentView | null,
  ports: null as Ports | null,
  portsError: null as string | null,
  /** The Settings sheet is open. */
  settingsShown: false,
  /** The players on this computer, and the one whose pieces are shown. */
  profiles: null as Profiles | null,
  /** At start, with more than one profile: who is practising? The window
   * waits under it until a profile is picked. */
  splashShown: false,
  /** The Profiles sheet is open. */
  profilesShown: false,
  /** A name being typed in the Profiles sheet: for a new profile, or the open one's. */
  profileEdit: null as { mode: "new" | "rename"; name: string } | null,
  /** A change to the profiles is on its way: nothing else can start until it is done. */
  profileBusy: false,
  /** Why the last change in the Profiles sheet did not go through. */
  profileMessage: null as string | null,
  /** "Take options" as last opened or closed, kept while the panel is redrawn. */
  optionsOpen: false,
  takes: [] as TakeSummary[],
  tempo: null as number | null,
  settings: loadSettings(),
  phase: { kind: "empty" } as Phase,
  error: null as string | null,
  /** The computer keyboard as a piano, while keyboard mode is on. */
  piano: null as VirtualPiano | null,
  keyLabel: ((c: string) => c) as (code: string) => string,
  /** A take from the computer keyboard is running: notes go to the recorder. */
  keyTake: false,
};

export let score: ScoreView;

/** The score pane, made once the page is there. */
export function initScore(view: ScoreView) {
  score = view;
}

export const synth = new Synth();

let ticker = 0;

/** Move the panel to another phase (see phase.ts), and the window with
 * it. Within a take only what changed is drawn: the strip above the score
 * is updated in place, its clock four times a second. */
export function setPhase(p: Phase) {
  const before = state.phase;
  state.phase = p;
  if (p.kind !== "starting" && p.kind !== "recording") state.keyTake = false;
  if (p.kind !== "recording") {
    score.setNow(null);
    clearWait();
  }
  if (p.kind !== "recording") {
    clearInterval(ticker);
    ticker = 0;
  } else if (!ticker) {
    ticker = window.setInterval(() => state.phase.kind === "recording" && updateRecording(state.phase), 250);
  }
  if (p.kind === "recording" && before.kind === "recording" && updateRecording(p)) return;
  const focus = isFocus(p);
  $("app").classList.toggle("focus", focus);
  void score.setLarge(focus);
  renderPanel();
}

export function setScreen(s: Screen) {
  state.screen = s;
  $("app").dataset.screen = s;
  if (s === "library") renderLibrary();
  else if (s === "auto") renderAuto();
  else renderTopbar();
}

/** Whether an Auto-schedule session is under way: the practice screen is
 * its wrapper. */
export function inSession(): boolean {
  return state.mode === "auto" && state.session !== null;
}

export function fail(e: unknown) {
  state.error = e instanceof Error ? e.message : String(e);
  renderError();
}

export function renderError() {
  const el = $("error");
  el.hidden = !state.error;
  el.innerHTML = "";
  if (state.error) {
    el.append(h("span", {}, state.error), h("button", { class: "ghost", onclick: () => ((state.error = null), renderError()) }, "Dismiss"));
  }
}

/** Counts segment/preview/report/profile navigations so an older async load
 * cannot overwrite a newer selection. */
let navGen = 0;

/** A navigation starts: its number. */
export function nav(): number {
  return ++navGen;
}

/** Whether navigation `gen` is still the latest. */
export function navIs(gen: number): boolean {
  return gen === navGen;
}

/** The latest navigation's number. */
export function navNow(): number {
  return navGen;
}
