// The computer keyboard: as a piano in keyboard mode, with the piano
// drawn along the bottom of the window, and the window's own keys (Space
// starts and stops a take, Escape closes a sheet).

import { $ } from "./dom";
import { SPAN, VirtualPiano, codesAt, keyLabels, keyOffset, pitchName } from "./keys";
import { PianoView } from "./pianoview";
import { closeProfiles } from "./profiles";
import { closeSettings } from "./settings";
import { openStep } from "./auto";
import { inSession, state, synth } from "./state";
import { parseNote } from "./synth";
import { startTake, stopTake } from "./take";

let pianoView: PianoView;

/** The piano along the bottom of the window, the computer keyboard as one,
 * and their letters. */
export function initKeyboard() {
  pianoView = new PianoView($("keyboard"), {
    down: (p) => {
      synth.start();
      playNote([0x90, p, 80]);
    },
    up: (p) => playNote([0x80, p, 0]),
  });
  $("octave-down").addEventListener("click", () => shiftLetters(-1));
  $("octave-up").addEventListener("click", () => shiftLetters(1));
  document.addEventListener("keydown", onKey);
  document.addEventListener("keyup", (e) => void onPianoKey(e, false));
  window.addEventListener("blur", releaseKeys);
  void keyLabels().then((l) => {
    state.keyLabel = l;
    syncKeyboard();
  });
}

/** The keys of the computer keyboard in keyboard mode; true if one was used. */
export function onPianoKey(e: KeyboardEvent, down: boolean): boolean {
  const piano = state.piano;
  if (!piano) return false;
  if (!down) {
    // Always release a key that was held, even if focus moved or a sheet opened.
    const msg = piano.up(e.code);
    if (!msg) return false;
    playNote(msg);
    return true;
  }
  if (e.ctrlKey || e.metaKey || e.altKey || state.settingsShown || state.profilesShown || state.splashShown) return false;
  if ((e.target as HTMLElement).closest?.("input, select, textarea")) return false;
  if (e.code === "ArrowLeft" || e.code === "ArrowRight") {
    e.preventDefault();
    shiftLetters(e.code === "ArrowRight" ? 1 : -1);
    return true;
  }
  if (keyOffset(e.code) === null) return false;
  e.preventDefault();
  // The first key pressed is the gesture that lets the window make sound.
  synth.start();
  const msg = e.repeat ? null : piano.down(e.code);
  if (msg) playNote(msg);
  return true;
}

/** Move the computer keyboard's letters up or down an octave. */
export function shiftLetters(by: 1 | -1) {
  if (state.piano?.shift(by)) syncKeyboard();
}

/** The window sounds the notes, unless a take sends them to a MIDI output. */
export function windowSound(): boolean {
  return !(state.keyTake && state.settings.clickPort);
}

/** A note from the computer keyboard or the mouse: heard, shown, and recorded during a take. */
export function playNote(msg: number[]) {
  const n = parseNote(msg);
  if (n) pianoView.setDown(n.pitch, n.on);
  if (windowSound()) synth.midi(msg);
  if (state.keyTake) void state.api.playKey(msg);
}

/** In wait mode, the keys the score waits for, marked on the drawn piano. */
export function showExpectedKeys(pitches: number[]) {
  pianoView?.setExpected(pitches);
}

/** In wait mode, a wrong key flashes red on the drawn piano. */
export function flashWrongKey(pitch: number) {
  pianoView?.flashWrong(pitch);
}

export function releaseKeys() {
  for (const m of state.piano?.releaseAll() ?? []) playNote(m);
}

/** Show or hide the piano at the bottom, with the letters on the keys they play. */
export function syncKeyboard() {
  if (!pianoView) return;
  const on = state.settings.keyboard;
  $("keyboard").hidden = !on;
  if (!on) {
    releaseKeys();
    state.piano = null;
    return;
  }
  const piano = (state.piano ??= new VirtualPiano(state.view?.cue.range));
  pianoView.setLabels((p) => codesAt(p - piano.base).map(state.keyLabel));
  $("keyboard-range").textContent = `Computer keyboard: ${pitchName(piano.base)} to ${pitchName(piano.base + SPAN)}${state.keyTake ? " · recording" : ""}`;
  // The same bounds as VirtualPiano.shift.
  ($("octave-down") as HTMLButtonElement).disabled = piano.base - 12 < 12;
  ($("octave-up") as HTMLButtonElement).disabled = piano.base + 12 + SPAN > 127;
}

export function onKey(e: KeyboardEvent) {
  if (state.splashShown) return;
  if (state.profilesShown) {
    if (e.key === "Escape") closeProfiles();
    return;
  }
  if (state.settingsShown) {
    if (e.key === "Escape") closeSettings();
    return;
  }
  if (onPianoKey(e, true)) return;
  if (e.code !== "Space" || e.repeat) return;
  const t = e.target as HTMLElement;
  if (t.closest("input, select, textarea, button, summary")) return;
  const p = state.phase.kind;
  if (p === "report" && inSession() && state.screen === "practice") {
    // In a session, on to the next step.
    e.preventDefault();
    void openStep();
  } else if ((p === "ready" || p === "report") && state.screen === "practice") {
    e.preventDefault();
    void startTake();
  } else if (p === "recording" || p === "starting") {
    e.preventDefault();
    stopTake();
  }
}
