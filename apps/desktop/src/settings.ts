// The Settings sheet: the piano, the clicks and the window's sound.

import { $, h, segmented } from "./dom";
import { releaseKeys } from "./keyboard";
import { renderPanel } from "./panel";
import { state } from "./state";
import { type Settings, storageSet } from "./storage";
import type { ClickSound } from "./types";

/** The gear that opens Settings, on both screens. */
export function settingsButton(): HTMLElement {
  return h("button", { class: "ghost settings-open", "aria-label": "Settings", title: "Piano, clicks and sound", onclick: () => openSettings() }, "⚙", h("span", {}, "Settings"));
}

/** What had the focus when Settings opened, to give it back on closing. */
let settingsOpener: HTMLElement | null = null;

export function openSettings() {
  releaseKeys();
  settingsOpener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  state.settingsShown = true;
  renderSettings();
  document.querySelector<HTMLElement>("#settings .sheet-close")?.focus();
}

export function closeSettings() {
  state.settingsShown = false;
  renderSettings();
  // The opener may have been redrawn or hidden since: then the Settings
  // button on the screen shown.
  const shown = (b: HTMLElement | null): b is HTMLElement => !!b?.isConnected && b.offsetParent !== null;
  (shown(settingsOpener) ? settingsOpener : [...document.querySelectorAll<HTMLElement>("#app .settings-open")].find(shown))?.focus();
  settingsOpener = null;
}

/** A control in the sheet, named so that it can be found again once the
 * sheet is redrawn: its kind, its group, and its text or label. */
export function controlKey(el: Element): string {
  return [el.tagName, el.closest("[role=radiogroup]")?.getAttribute("aria-label") ?? "", (el.closest("label") ?? el).textContent].join("|");
}

/** The piano, the clicks and the computer keyboard: set once, so kept out
 * of the way in a sheet over the window. */
export function renderSettings() {
  const el = $("settings");
  // Redrawn on every change: the control that had the focus keeps it.
  const focused = el.contains(document.activeElement) ? controlKey(document.activeElement!) : null;
  el.hidden = !state.settingsShown;
  el.innerHTML = "";
  if (!state.settingsShown) return;
  const s = state.settings;
  const ports = state.ports;
  const set = (patch: Partial<Settings>) => {
    Object.assign(s, patch);
    storageSet("settings", s);
    renderSettings();
    renderPanel();
  };
  const inputs: [string, string][] = [["", "Automatic: the only input"]];
  for (const n of ports?.inputs ?? []) inputs.push([n, n]);
  // A saved port that is not connected now stays choosable, as with a select.
  if (s.port && !inputs.some(([v]) => v === s.port)) inputs.push([s.port, `${s.port} (not found)`]);
  const outputs: [string, string][] = [["", s.keyboard ? "This window (no MIDI)" : "Named like the input"]];
  for (const n of ports?.outputs ?? []) outputs.push([n, n]);
  if (s.clickPort && !outputs.some(([v]) => v === s.clickPort)) outputs.push([s.clickPort, `${s.clickPort} (not found)`]);
  const sheet = h(
    "div",
    { class: "sheet", role: "dialog", "aria-modal": "true", "aria-labelledby": "settings-title" },
    h("div", { class: "sheet-head" }, h("h2", { id: "settings-title" }, "Settings"), h("button", { class: "primary sheet-close", onclick: closeSettings }, "Done")),
    state.portsError ? h("p", { class: "notice" }, state.portsError) : null,
    h(
      "label",
      { class: "toggle" },
      h("input", { type: "checkbox", checked: s.keyboard, onchange: (e: Event) => set({ keyboard: (e.target as HTMLInputElement).checked }) }),
      h("span", {}, "Computer keyboard instead of the piano", h("small", {}, "To try things out without MIDI: a piano appears at the bottom, played by touch, with the mouse or with the letters on its keys. Notes sound in this window; during a take, they and the clicks go to the MIDI output chosen under Clicks to, if any.")),
    ),
    h("div", { class: "field stacked" }, h("span", {}, "MIDI input"), segmented("MIDI input", inputs, s.port ?? "", (v) => set({ port: v || null }), true)),
    h("button", { class: "ghost", onclick: () => void loadPorts() }, "Look for the piano again"),
    h(
      "div",
      { class: "field stacked" },
      h("span", {}, "Click sound"),
      segmented(
        "Click sound",
        [
          ["piano", "High piano note"],
          ["drums", "Woodblock (drum channel)"],
          ["off", "None: count on screen"],
        ],
        s.click,
        (v) => set({ click: v as ClickSound }),
        true,
      ),
    ),
    h("div", { class: "field stacked" }, h("span", {}, "Clicks to"), segmented("Clicks to", outputs, s.clickPort ?? "", (v) => set({ clickPort: v || null }), true)),
    state.library ? h("p", { class: "muted small log" }, "Event log: ", state.library.db_path) : null,
  );
  el.append(sheet);
  if (focused) [...sheet.querySelectorAll<HTMLElement>("button, input")].find((c) => controlKey(c) === focused)?.focus();
}

export async function loadPorts() {
  try {
    state.ports = await state.api.ports();
    state.portsError = state.ports.inputs.length ? null : "No MIDI input found. Connect the piano over USB.";
  } catch (e) {
    state.ports = null;
    state.portsError = String(e);
  }
  renderPanel();
  renderSettings();
}
