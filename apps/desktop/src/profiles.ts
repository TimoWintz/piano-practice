// The Profiles sheet: who is practising. Each profile has its own pieces,
// takes and grades; changing it starts the window afresh.

import { $, h } from "./dom";
import { releaseKeys } from "./keyboard";
import { forgetSession, refreshHome } from "./auto";
import { forgetLibrary, refreshLibrary } from "./library";
import { isFocus } from "./phase";
import { reviewSaving } from "./review";
import { controlKey } from "./settings";
import { fail, nav, score, setPhase, setScreen, state } from "./state";
import type { Profiles } from "./types";

/** On the pieces screen, whose pieces they are; tapping it opens Profiles. */
export function renderProfileButton() {
  for (const el of document.querySelectorAll<HTMLElement>("#library-profile, #auto-profile")) profileButton(el);
}

function profileButton(el: HTMLElement) {
  el.innerHTML = "";
  const name = state.library?.profile;
  if (!name) return;
  el.append(
    h(
      "button",
      { class: "ghost profile-open", "aria-label": `Profile: ${name}. Change profile`, title: "Who is practising", onclick: () => openProfiles() },
      h("span", { class: "avatar", "aria-hidden": "true" }, initial(name)),
      h("span", { class: "profile-name" }, name),
    ),
  );
}

export function initial(name: string): string {
  return [...name.trim()][0]?.toUpperCase() ?? "?";
}

let profilesOpener: HTMLElement | null = null;

/** Counts the changes to the profiles made from this window: a list asked
 * for before one of them is out of date when it arrives. */
let profilesGen = 0;

/** Keep the open profile's name, as the list read from disk gives it (the
 * CLI may have renamed it), on the button and in the library. */
export function syncProfileName() {
  const ps = state.profiles;
  const open = ps && (ps.current === null ? ps.profiles[0] : ps.profiles.find((p) => p.id === ps.current));
  if (open && state.library && state.library.profile !== open.name) {
    state.library.profile = open.name;
    renderProfileButton();
  }
}

export function openProfiles() {
  releaseKeys();
  profilesOpener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  state.profilesShown = true;
  state.profileEdit = null;
  state.profileMessage = null;
  renderProfiles();
  document.querySelector<HTMLElement>("#profiles .sheet-close")?.focus();
  // The list may have changed outside the window (`piano profile add`).
  const gen = profilesGen;
  void state.api
    .profiles()
    .then((p) => {
      if (gen !== profilesGen || state.profileBusy) return;
      state.profiles = p;
      syncProfileName();
      if (state.profilesShown && !state.profileEdit) renderProfiles();
    })
    .catch(fail);
}

/** Close the sheet; give the focus back to what opened it, unless the
 * pieces are about to be redrawn (`refocus` false). */
export function closeProfiles(refocus = true) {
  state.profilesShown = false;
  state.profileEdit = null;
  renderProfiles();
  if (refocus) {
    const back = profilesOpener?.isConnected ? profilesOpener : document.querySelector<HTMLElement>("#library .profile-open");
    back?.focus();
  }
  profilesOpener = null;
}

export function startEdit(mode: "new" | "rename", name: string) {
  state.profileEdit = { mode, name };
  state.profileMessage = null;
  renderProfiles();
}

/** Leave the name box, and put the focus on the button that opened it. */
export function cancelEdit() {
  const mode = state.profileEdit?.mode;
  state.profileEdit = null;
  state.profileMessage = null;
  renderProfiles();
  document.querySelector<HTMLElement>(`#profiles [data-action="${mode}"]`)?.focus();
}

/** A change to the profiles, one at a time: the sheet's buttons are off
 * until it is done. Returns the new list, or null if it was refused. */
export async function profileRequest(act: () => Promise<Profiles>): Promise<Profiles | null> {
  if (state.profileBusy) return null;
  state.profileBusy = true;
  state.profileMessage = null;
  profilesGen++;
  renderProfiles();
  try {
    const ps = await act();
    state.profiles = ps;
    return ps;
  } catch (e) {
    state.profileMessage = e instanceof Error ? e.message : String(e);
    return null;
  } finally {
    state.profileBusy = false;
    if (state.profilesShown) renderProfiles();
  }
}

/** Show another profile's pieces: whatever was open belonged to the last one. */
export async function changeProfile(act: () => Promise<Profiles>) {
  if (isFocus(state.phase) || state.profileBusy) return;
  // A correction still being saved belongs to the profile open now.
  if (reviewSaving()) {
    state.profileBusy = true;
    renderProfiles();
    while (reviewSaving()) await reviewSaving();
    state.profileBusy = false;
  }
  if (!(await profileRequest(act))) return;
  nav();
  state.view = null;
  state.takes = [];
  state.tempo = null;
  score.setResults([], []);
  setPhase({ kind: "empty" });
  forgetLibrary();
  // The session and the home were the other profile's, and so is a take
  // whose report was still showing.
  forgetSession();
  closeProfiles(false);
  setScreen(state.mode === "auto" ? "auto" : "library");
  try {
    await refreshLibrary();
    if (state.mode === "auto") await refreshHome();
  } catch (e) {
    fail(e);
  }
  document.querySelector<HTMLElement>(`#${state.mode === "auto" ? "auto" : "library"} .profile-open`)?.focus();
}

export async function saveProfileName() {
  const edit = state.profileEdit;
  const current = state.profiles?.current;
  if (!edit || state.profileBusy) return;
  const name = edit.name.trim();
  if (!name) {
    state.profileMessage = "Type a name first.";
    renderProfiles();
    return;
  }
  if (edit.mode === "new") {
    await changeProfile(() => state.api.createProfile(name));
    return;
  }
  if (current == null) return;
  if (await profileRequest(() => state.api.renameProfile(current, name))) {
    syncProfileName();
    cancelEdit();
  }
}

/** Who is practising: each profile has the pieces it added, its segments
 * and its takes. Tap one to open it; the open one can be renamed. */
export function renderProfiles() {
  const el = $("profiles");
  // Redrawn on every change: the control that had the focus keeps it.
  const focused = el.contains(document.activeElement) ? controlKey(document.activeElement!) : null;
  el.hidden = !state.profilesShown;
  el.innerHTML = "";
  if (!state.profilesShown) return;
  const ps = state.profiles;
  const taking = isFocus(state.phase);
  const waiting = state.profileBusy;
  const edit = state.profileEdit;
  const currentName = ps?.profiles.find((p) => p.id === ps.current)?.name ?? state.library?.profile ?? "";
  const list = h("div", { class: "profile-list", role: "group", "aria-label": "Profiles" });
  for (const p of ps?.profiles ?? []) {
    const open = ps!.current === null || p.id === ps!.current;
    list.append(
      h(
        "button",
        {
          class: `profile${open ? " open" : ""}`,
          "aria-current": open ? "true" : undefined,
          disabled: taking || waiting,
          onclick: () => (open ? closeProfiles() : void changeProfile(() => state.api.switchProfile(p.id))),
        },
        h("span", { class: "avatar", "aria-hidden": "true" }, initial(p.name)),
        h("span", { class: "profile-name" }, p.name),
        open ? h("span", { class: "muted small" }, "Open") : null,
      ),
    );
  }
  const form = edit
    ? h(
        "form",
        {
          class: "profile-form",
          onsubmit: (e: Event) => {
            e.preventDefault();
            void saveProfileName();
          },
        },
        h(
          "label",
          { class: "field stacked" },
          h("span", {}, edit.mode === "new" ? "Name of the new profile" : `New name for ${currentName}`),
          h("input", {
            type: "text",
            id: "profile-name-input",
            maxlength: 40,
            autocomplete: "off",
            value: edit.name,
            oninput: (e: Event) => (edit.name = (e.target as HTMLInputElement).value),
            onkeydown: (e: KeyboardEvent) => {
              if (e.key === "Escape") {
                e.stopPropagation();
                cancelEdit();
              }
            },
          }),
        ),
        h(
          "div",
          { class: "profile-actions" },
          h("button", { type: "submit", class: "primary", disabled: waiting || (edit.mode === "new" && taking) }, edit.mode === "new" ? "Make it and open it" : "Rename"),
          h("button", { type: "button", class: "ghost", disabled: waiting, onclick: cancelEdit }, "Cancel"),
        ),
      )
    : ps?.current != null
    ? h(
        "div",
        { class: "profile-actions" },
        h("button", { class: "ghost", "data-action": "new", disabled: taking || waiting, onclick: () => startEdit("new", "") }, "+ New profile"),
        h("button", { class: "ghost", "data-action": "rename", disabled: waiting, onclick: () => startEdit("rename", currentName) }, `Rename ${currentName}`),
      )
    : null;
  const sheet = h(
    "div",
    { class: "sheet", role: "dialog", "aria-modal": "true", "aria-labelledby": "profiles-title", "aria-busy": waiting ? "true" : undefined },
    h("div", { class: "sheet-head" }, h("h2", { id: "profiles-title" }, "Who is practising?"), h("button", { class: "primary sheet-close", onclick: () => closeProfiles() }, "Done")),
    h("p", { class: "muted small" }, "Each profile has the pieces it added, with their segments, and its own takes and grades."),
    ps?.current === null ? h("p", { class: "notice" }, "PIANO_DB names the event log, so there are no other profiles.") : null,
    taking ? h("p", { class: "notice" }, "Stop the take before changing profile.") : null,
    list,
    form,
    state.profileMessage ? h("p", { class: "notice", role: "alert" }, state.profileMessage) : null,
  );
  el.append(sheet);
  const input = sheet.querySelector<HTMLInputElement>("#profile-name-input");
  if (input && !focused) {
    // The name box has just opened.
    input.focus();
    input.select();
  } else if (focused) {
    const again = [...sheet.querySelectorAll<HTMLElement>("button, input")].find((c) => controlKey(c) === focused);
    // A control that is off now (while waiting) cannot hold the focus: the dialog keeps it.
    if (again && !(again as HTMLButtonElement).disabled) again.focus();
    else (input ?? sheet.querySelector<HTMLElement>(".sheet-close"))?.focus();
  }
}

/** Called when the player has picked a profile at start. */
let splashDone: (() => void) | null = null;
/** The profile picked at start is being opened: the buttons wait. */
let splashBusy = false;
/** The profile last picked at start, to keep the focus on it if opening it failed. */
let splashPicked: string | null = null;

/** At start, with more than one profile, ask who is practising before
 * anything is loaded: resolves once the profile picked is open. With one
 * profile (or `$PIANO_DB`) there is nothing to ask. */
export function chooseAtStart(): Promise<void> {
  const ps = state.profiles;
  if (!ps || ps.current === null || ps.profiles.length < 2) return Promise.resolve();
  state.splashShown = true;
  $("app").inert = true;
  renderSplash();
  return new Promise((resolve) => (splashDone = resolve));
}

async function pickAtStart(id: string) {
  if (splashBusy) return;
  splashPicked = id;
  if (id !== state.profiles?.current) {
    splashBusy = true;
    renderSplash();
    try {
      state.profiles = await state.api.switchProfile(id);
    } catch (e) {
      fail(e);
      return;
    } finally {
      splashBusy = false;
      renderSplash();
    }
  }
  state.splashShown = false;
  $("app").inert = false;
  renderSplash();
  splashDone?.();
  splashDone = null;
}

/** Up and down move between the names, as in a list. */
function splashArrows(e: KeyboardEvent) {
  if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
  const buttons = [...(e.currentTarget as HTMLElement).querySelectorAll<HTMLButtonElement>("button")];
  const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
  const next = buttons[(at + (e.key === "ArrowDown" ? 1 : -1) + buttons.length) % buttons.length];
  e.preventDefault();
  next?.focus();
}

/** The window as it opens, with more than one profile: one big button per
 * player, the one used last first in focus. */
export function renderSplash() {
  const el = $("splash");
  el.hidden = !state.splashShown;
  el.innerHTML = "";
  if (!state.splashShown) return;
  const ps = state.profiles!;
  const list = h("div", { class: "profile-list", role: "group", "aria-label": "Profiles", onkeydown: splashArrows });
  for (const p of ps.profiles) {
    const last = p.id === ps.current;
    list.append(
      h(
        "button",
        { class: `profile${last ? " open" : ""}`, "data-profile": p.id, disabled: splashBusy, onclick: () => void pickAtStart(p.id) },
        h("span", { class: "avatar", "aria-hidden": "true" }, initial(p.name)),
        h("span", { class: "profile-name" }, p.name),
        last ? h("span", { class: "muted small" }, "Last time") : null,
      ),
    );
  }
  el.append(
    h(
      "div",
      { class: "splash-card", role: "dialog", "aria-modal": "true", "aria-labelledby": "splash-title", "aria-busy": splashBusy ? "true" : undefined },
      h("p", { class: "splash-app" }, "Piano Practice"),
      h("h1", { id: "splash-title" }, "Who is practising?"),
      list,
      h("p", { class: "muted small" }, "Each profile has its own pieces, takes and grades. The button with your name, at the top, changes it later."),
    ),
  );
  const want = splashPicked ?? ps.current;
  list.querySelector<HTMLButtonElement>(`button[data-profile="${CSS.escape(want ?? "")}"]:not(:disabled)`)?.focus();
}
