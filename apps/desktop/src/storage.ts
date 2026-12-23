// What the window keeps between runs: its settings, and small records
// in local storage that are a convenience, never needed.

import type { ClickSound } from "./types";

export interface Settings {
  cold: boolean;
  countIn: number;
  metronome: boolean;
  click: ClickSound;
  port: string | null;
  clickPort: string | null;
  /** Play on the computer keyboard instead of the piano. */
  keyboard: boolean;
  /** Listen to the piano with a microphone instead of MIDI. */
  microphone: boolean;
  /** Which microphone: null for the system's own choice. */
  microphoneName: string | null;
  /** Wait mode: the score waits for each onset, untimed; no count-in or
   * metronome, and the take is not graded. */
  wait: boolean;
}

export const DEFAULTS: Settings = { cold: true, countIn: 1, metronome: false, click: "piano", port: null, clickPort: null, keyboard: false, microphone: false, microphoneName: null, wait: false };

export function loadSettings(): Settings {
  try {
    return { ...DEFAULTS, ...JSON.parse(localStorage.getItem("settings") ?? "{}") };
  } catch {
    return { ...DEFAULTS };
  }
}

export function storageGet(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

export function storageSet(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Settings and the like are a convenience; nothing is lost without them.
  }
}
