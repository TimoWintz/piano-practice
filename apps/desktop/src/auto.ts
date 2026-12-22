// Auto schedule (docs/DESIGN.md, Two modes): the home screen, where the
// player picks a time budget and sees the repertoire's health and the
// week's minutes; and a session, which reuses the practice screen (score,
// take, report) inside a wrapper that says how long is left, how far it
// has come, and why this item now. The planner (crates/schedule) decides
// everything; this file only shows it and passes on what the player does:
// a take saved, `Next item`, a step down or up or a variant picked, the
// target tempo, archiving the segment, an extra once it runs dry.

import { $, barsLabel, h, segmented } from "./dom";
import { refreshLibrary } from "./library";
import { renderTopbar, selectSegment } from "./practice";
import { renderProfileButton } from "./profiles";
import { settingsButton } from "./settings";
import { STATUSES, confirmButton, statusChange, statusControl } from "./status";
import { fail, inSession, renderError, score, setPhase, setScreen, state } from "./state";
import { storageSet } from "./storage";
import { startTake } from "./take";
import type { Action, Hands, Health, Home, SessionView, StepKind, StepView } from "./types";

// ------------------------------------------------------------------ mode

/** Auto schedule · Free play: the two top-level modes over one log. The
 * pieces screen keeps its head, so every switch follows the mode. */
export function modeSwitch(): HTMLElement {
  const modes: ["auto" | "free", string][] = [
    ["auto", "Auto schedule"],
    ["free", "Free play"],
  ];
  return h(
    "div",
    { class: "segmented mode-switch", role: "radiogroup", "aria-label": "Mode" },
    ...modes.map(([m, text]) =>
      h("button", { role: "radio", "data-mode": m, "aria-checked": String(state.mode === m), onclick: () => state.mode !== m && void setMode(m) }, text),
    ),
  );
}

function syncModeSwitches() {
  for (const b of document.querySelectorAll<HTMLElement>(".mode-switch [data-mode]")) b.setAttribute("aria-checked", String(b.dataset.mode === state.mode));
}

export async function setMode(m: "auto" | "free") {
  state.mode = m;
  syncModeSwitches();
  if (m === "free") {
    setScreen("library");
    return;
  }
  setScreen("auto");
  await refreshHome();
}

// ------------------------------------------------------------------ home

export async function refreshHome() {
  try {
    const [home, session] = await Promise.all([state.api.autoHome(), state.api.sessionView()]);
    state.home = home;
    if (session) setSession(session);
    else state.session = null;
    if (state.screen === "auto") renderAuto();
  } catch (e) {
    fail(e);
  }
}

statusChange(() => {
  if (state.mode === "auto" || state.home) void refreshHome();
});

function setSession(v: SessionView | null) {
  state.session = v;
  state.sessionAt = Date.now();
}

const HEALTH: { key: keyof Health; label: string; hint: string }[] = [
  { key: "learning", label: "Learning", hint: "on the ladder" },
  { key: "solid", label: "Solid", hint: "remembered well" },
  { key: "needs_refresh", label: "Needs refresh", hint: "due a cold review" },
];

function minutesText(m: number): string {
  return m > 0 && m < 1 ? "under a minute" : `${Math.round(m)} min`;
}

/** The Auto-schedule screen: the home, or how the session ended. */
export function renderAuto() {
  const el = $("auto");
  el.innerHTML = "";
  el.append(
    h(
      "div",
      { class: "library-head" },
      h("h1", {}, "Piano Practice"),
      modeSwitch(),
      h("span", { id: "auto-profile" }),
      settingsButton(),
    ),
  );
  renderProfileButton();
  const home = state.home;
  if (!home) {
    el.append(h("p", { class: "muted" }, "Loading…"));
    return;
  }
  const v = state.session;
  const body = h("div", { class: "auto-body" });
  el.append(body);
  if (v && !v.step) body.append(endCard(v));
  else if (v?.step) body.append(resumeCard(v));
  else body.append(startCard(home));
  if (home.empty) body.append(emptyCard(home));
  else body.append(healthCard(home));
  const pieces = piecesCard(home);
  if (pieces) body.append(pieces);
}

function startCard(home: Home): HTMLElement {
  if (!home.budgets.includes(state.budget)) state.budget = home.default_budget;
  const start = h(
    "button",
    { class: "primary start-session", disabled: !!home.empty || state.sessionBusy, onclick: () => void startSession() },
    "Start session",
  );
  return h(
    "section",
    { class: "auto-card start" },
    h("h2", {}, "How long do you have?"),
    segmented(
      "Time budget",
      home.budgets.map((m) => [String(m), `${m} min`]),
      String(state.budget),
      (m) => {
        state.budget = Number(m);
        storageSet("budget", state.budget);
      },
    ),
    start,
    h(
      "p",
      { class: "muted small" },
      "The planner picks what to play next and explains why. Skip, step down or change the tempo whenever it does not suit you.",
    ),
    home.skipped_today ? h("p", { class: "muted small" }, `${home.skipped_today} item${home.skipped_today === 1 ? "" : "s"} skipped for today.`) : null,
  );
}

function resumeCard(v: SessionView): HTMLElement {
  return h(
    "section",
    { class: "auto-card start" },
    h("h2", {}, "Session under way"),
    h("p", {}, `${clock(remaining(v))} left · ${takesText(v.takes)}`),
    h(
      "div",
      { class: "row" },
      h("button", { class: "primary", onclick: () => void openStep() }, "Resume"),
      h("button", { class: "ghost", onclick: () => void finishSession() }, "End session"),
    ),
  );
}

function emptyCard(home: Home): HTMLElement {
  const none = home.empty === "no_pieces";
  return h(
    "section",
    { class: "auto-card empty-state" },
    h("h2", {}, none ? "Nothing to practise yet" : "Everything is paused"),
    h(
      "p",
      {},
      none
        ? "Add a piece in Free play, then mark it Active: Auto schedule starts its segments one by one and brings them back for review."
        : "Auto schedule only practises pieces you mark Active (learning new segments and reviewing them) or Maintaining (reviews only). Paused pieces stay in Free play.",
    ),
    none
      ? h("button", { class: "primary", onclick: () => void setMode("free") }, "Choose pieces in Free play ›")
      : h("p", { class: "muted small" }, "Pick a status for a piece below, or in Free play."),
  );
}

function healthCard(home: Home): HTMLElement {
  return h(
    "section",
    { class: "auto-card health", "aria-label": "Repertoire health" },
    h("h2", {}, "Your repertoire"),
    h(
      "div",
      { class: "health-row" },
      ...HEALTH.map((x) =>
        h(
          "div",
          { class: `health-cell health-${x.key}` },
          h("strong", {}, String(home.health[x.key])),
          h("span", {}, x.label),
          h("small", { class: "muted" }, x.hint),
        ),
      ),
      h("div", { class: "health-cell minutes" }, h("strong", {}, minutesText(home.weekly_minutes)), h("span", {}, "this week"), h("small", { class: "muted" }, `${minutesText(home.today_minutes)} today`)),
    ),
    home.health.not_started ? h("p", { class: "muted small" }, `${home.health.not_started} segment${home.health.not_started === 1 ? "" : "s"} not started yet: new ones come in score order, a couple a day.`) : null,
  );
}

function piecesCard(home: Home): HTMLElement | null {
  if (!home.pieces.length) return null;
  return h(
    "section",
    { class: "auto-card pieces" },
    h("h2", {}, "Pieces"),
    h(
      "ul",
      { class: "auto-pieces" },
      ...home.pieces.map((p) =>
        h(
          "li",
          {},
          h(
            "div",
            { class: "auto-piece-text" },
            h("span", { class: "piece-title" }, p.title),
            h(
              "span",
              { class: "muted small" },
              p.status === "paused"
                ? STATUSES.find((s) => s.key === "paused")!.hint
                : `${p.health.learning} learning · ${p.health.solid} solid · ${p.health.needs_refresh} needs refresh · ${p.health.not_started} not started`,
            ),
          ),
          statusControl(p.piece_id, p.status, p.title, true),
        ),
      ),
    ),
    h("button", { class: "ghost", onclick: () => void setMode("free") }, "Open pieces in Free play ›"),
  );
}

/** How the session ended, and what the player may still pick. */
function endCard(v: SessionView): HTMLElement {
  const extras = v.extras;
  return h(
    "section",
    { class: "auto-card end", "aria-live": "polite" },
    h("h2", {}, v.message ?? "Session over"),
    h("p", { class: "muted" }, `${takesText(v.takes)} · ${v.items} item${v.items === 1 ? "" : "s"}${v.end === "nothing_to_offer" && remaining(v) > 30 ? ` · ${clock(remaining(v))} left` : ""}`),
    v.suggest_activate
      ? h(
          "div",
          { class: "notice with-action" },
          h("span", {}, "Mark a piece Active to start learning new segments."),
          h("button", { class: "ghost", onclick: () => void finishSession("free") }, "Free play ›"),
        )
      : null,
    // Only Maintaining pieces: a quiet line, no button.
    v.hint ? h("p", { class: "muted small" }, v.hint) : null,
    extras.length ? h("h3", {}, "Want a little more?") : null,
    extras.length
      ? h(
          "div",
          { class: "extras" },
          ...extras.map((x) =>
            h(
              "button",
              { class: "extra", disabled: state.sessionBusy, onclick: () => void act({ action: "extra", base_id: x.base_id, kind: x.kind }) },
              h("strong", {}, EXTRA[x.kind] ?? "More practice"),
              h("span", {}, `${x.piece_title} · ${barsLabel(x.spec)} · ${stepText(x.hands, x.tempo_percent)}`),
            ),
          ),
        )
      : null,
    h("button", { class: extras.length ? "ghost" : "primary", onclick: () => void finishSession() }, "Finish"),
  );
}

const EXTRA: Partial<Record<StepKind, string>> = {
  play_through: "A play-through",
  acquisition: "More warm practice",
  probe: "One more new segment",
};

// --------------------------------------------------------------- session

function remaining(v: SessionView): number {
  return Math.max(0, v.remaining_secs - (Date.now() - state.sessionAt) / 1000);
}

function clock(secs: number): string {
  const s = Math.round(secs);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

function takesText(n: number): string {
  return `${n} take${n === 1 ? "" : "s"}`;
}

const HANDS: Record<Hands, string> = { both: "Both hands", right: "Right hand", left: "Left hand" };

function stepText(hands: Hands, pct: number): string {
  return pct === 100 ? HANDS[hands] : `${HANDS[hands]} · ${pct}%`;
}

export async function startSession() {
  if (state.sessionBusy) return;
  state.sessionBusy = true;
  try {
    state.error = null;
    renderError();
    setSession(await state.api.sessionStart(state.budget));
    state.stepOpts = null;
  } catch (e) {
    fail(e);
    return;
  } finally {
    state.sessionBusy = false;
    if (state.screen === "auto") renderAuto();
  }
  await openStep();
}

/** A take saved in the session, recorded when the player leaves its
 * report: a grade corrected in the report is then in the log, for the
 * planner's block as for the learner. */
let pendingTake: number | null = null;

/** Another profile is open: its session starts afresh, and a take saved
 * in the last one is not recorded in it. */
export function forgetSession() {
  pendingTake = null;
  state.session = null;
  state.home = null;
  state.stepOpts = null;
  state.playedStep = null;
}

/** A take was saved: it is recorded in the session once its report is
 * left (Continue), so a corrected grade counts. */
export function recordInSession(takeId: number) {
  if (!inSession()) return;
  pendingTake = takeId;
  if (state.screen === "practice") renderTopbar();
}

/** Record the take whose report is being left: the learner is rebuilt from
 * the log and the planner picks again. If that fails, the session is
 * fetched again rather than left on a stale step. */
async function recordPending() {
  const takeId = pendingTake;
  if (takeId === null) return;
  pendingTake = null;
  try {
    setSession(await state.api.sessionAct({ action: "record", take_id: takeId }));
  } catch (e) {
    fail(e);
    try {
      setSession(await state.api.sessionView());
    } catch {
      // The error above says what went wrong.
    }
  }
}

/** Show the session's step: its segment on the score, ready to record; or,
 * once the session is over, how it ended. */
export async function openStep(reload = false) {
  await recordPending();
  const v = state.session;
  if (!v) return;
  score.setResults([], []);
  const step = v.step;
  if (!step) {
    setScreen("auto");
    return;
  }
  // Wait mode as the planner suggests it, and the metronome off until the
  // player switches it on; both kept while the same step is offered again
  // (a mini-block).
  const key = `${step.item_id}:${step.kind}:${step.phase}:${step.wait_mode}`;
  if (state.stepOpts?.key !== key) state.stepOpts = { key, metronome: false, wait: step.wait_mode };
  if (reload || state.view?.segment_id !== step.item_id) {
    await selectSegment(step.item_id);
  } else {
    setPhase({ kind: "ready" });
    setScreen("practice");
  }
}

/** Do what the player asked, and show the step the planner offers now. */
export async function act(action: Action) {
  if (state.sessionBusy) return;
  state.sessionBusy = true;
  // Its buttons show they wait.
  if (state.screen === "practice" && state.phase.kind === "ready") setPhase({ kind: "ready" });
  const before = state.session?.step;
  try {
    state.error = null;
    renderError();
    setSession(await state.api.sessionAct(action));
  } catch (e) {
    fail(e);
    state.sessionBusy = false;
    redraw();
    return;
  }
  state.sessionBusy = false;
  // A new target tempo or an archive changes the segment's view, and the
  // library Free play shows.
  const changed = action.action === "tempo" || action.action === "archive";
  if (changed) void refreshLibrary().catch(fail);
  await openStep(changed || before?.item_id !== state.session?.step?.item_id);
}

/** Draw what shows again, after a session request. */
function redraw() {
  if (state.screen === "auto") renderAuto();
  else if (state.phase.kind === "ready") setPhase({ kind: "ready" });
}

export async function finishSession(then: "auto" | "free" = "auto") {
  // The session ends: a take whose report shows needs no more recording.
  pendingTake = null;
  try {
    await state.api.sessionFinish();
  } catch (e) {
    fail(e);
  }
  state.session = null;
  state.stepOpts = null;
  score.setResults([], []);
  setPhase({ kind: "empty" });
  state.view = null;
  if (then === "free") {
    await setMode("free");
    return;
  }
  setScreen("auto");
  await refreshHome();
}

/** The take's options in a session: cold for a cold pass unless wait mode
 * is on; wait mode as suggested or switched; the metronome only if the
 * player switched it on. */
export function sessionTakeOptions(): { cold: boolean; metronome: boolean; wait: boolean } | null {
  const step = state.session?.step;
  if (!inSession() || !step || state.view?.segment_id !== step.item_id) return null;
  const o = state.stepOpts ?? { metronome: false, wait: step.wait_mode };
  return { cold: step.cold && !o.wait, metronome: o.metronome && !o.wait, wait: o.wait };
}

const KIND: Record<StepKind, string> = {
  cold_review: "Cold review",
  probe: "New segment",
  acquisition: "Learning",
  repair: "Repair",
  play_through: "Play-through",
};

const PHASE: Record<StepView["phase"], string | null> = { opener: "Opener", core: null, closer: "To finish", extra: "Extra" };

/** Above the score during a session: the way out, what is being played and
 * why, the time left and how far the session has come. */
export function sessionTopbar(): HTMLElement[] {
  const v = state.session!;
  // During a take and its report, the step played: the planner may have
  // moved on already.
  const played = state.phase.kind !== "ready" && state.playedStep?.item_id === state.view?.segment_id ? state.playedStep : null;
  const step = played ?? v.step;
  const elapsed = Math.min(1, 1 - remaining(v) / Math.max(1, v.budget_secs));
  const time = h("span", { id: "session-clock", class: "session-clock" }, `${clock(remaining(v))} left`);
  const bar = h("div", { class: "session-progress", role: "progressbar", "aria-label": "Session time used", "aria-valuemin": "0", "aria-valuemax": "100", "aria-valuenow": String(Math.round(elapsed * 100)) }, h("span", { style: `width: ${(elapsed * 100).toFixed(1)}%` }));
  return [
    h(
      "div",
      { class: "topbar-row" },
      h("button", { class: "ghost back", onclick: () => void finishSession() }, "End session"),
      h(
        "div",
        { class: "titles" },
        h("h2", {}, step ? `${step.piece_title}` : "Auto schedule"),
        h("div", { class: "seg-line" }, step ? [barsLabel(step.spec), stepText(step.hands, step.tempo_percent), `${step.tempo_bpm} bpm`].join(" · ") : ""),
      ),
      h("div", { class: "session-meta" }, time, h("span", { class: "muted small" }, takesText(v.takes + (pendingTake === null ? 0 : 1)))),
      settingsButton(),
    ),
    bar,
  ];
}

let clockTimer = 0;

/** The session's clock, ticking while its top bar shows. The bar stays in
 * the page on other screens, only hidden: the clock stops there, and
 * starts again when the practice screen draws the bar. */
export function tickSessionClock() {
  clearInterval(clockTimer);
  clockTimer = window.setInterval(() => {
    const el = document.getElementById("session-clock");
    const v = state.session;
    if (!el || !v || state.screen !== "practice") {
      clearInterval(clockTimer);
      return;
    }
    el.textContent = `${clock(remaining(v))} left`;
  }, 1000);
}

/** The panel beside the score before a session's take: the step, why it was
 * chosen, Record, and the escape hatches. */
export function sessionPanel(): Node[] {
  const v = state.session!;
  const step = v.step!;
  const busy = state.sessionBusy;
  const o = state.stepOpts ?? { key: "", metronome: false, wait: step.wait_mode };
  const out: Node[] = [];
  const phase = PHASE[step.phase];
  out.push(
    h(
      "div",
      { class: `card step-card kind-${step.kind}` },
      // The reason says opener or extra itself.
      h("div", { class: "label" }, [step.phase === "closer" ? phase : null, KIND[step.kind], step.kind === "probe" && !o.wait ? "cold" : null].filter(Boolean).join(" · ")),
      h("div", { class: "step-what" }, `${barsLabel(step.spec)} · ${stepText(step.hands, step.tempo_percent)}`),
      h("div", { class: "step-why" }, h("span", { class: "muted small" }, "Why now: "), step.reason),
    ),
  );
  const record = h("button", { class: "record", disabled: busy, onclick: () => void startTake(), title: "Space" }, h("span", { class: "dot" }), step.phase === "closer" ? "Play it" : "Record");
  if (step.phase === "closer") {
    out.push(
      h("p", { class: "small" }, "To close the session: a warm play-through. It is graded and you see its report, but it is not a cold review."),
      h("div", { class: "row" }, record, h("button", { class: "ghost", onclick: () => void finishSession() }, "Finish now")),
    );
  } else if (step.kind === "probe") {
    out.push(
      h("p", { class: "small" }, "A new segment: play it once, cold, both hands at full tempo, to see where it starts. If it goes well, it is learnt already."),
      record,
      h("button", { class: "secondary wide", disabled: busy, onclick: () => void act({ action: "step_down" }) }, "Start on ladder"),
    );
  } else {
    out.push(record);
  }
  if (step.cold && !o.wait) out.push(h("p", { class: "muted small center" }, "Cold: no warm-up and no metronome; keep going through slips. Feedback comes after."));

  // Guidance: wait mode as suggested, the metronome off; both switchable.
  const toggles: Node[] = [];
  if (!step.cold || o.wait) {
    toggles.push(
      toggle("Metronome", o.metronome && !o.wait, o.wait, "Clicks through the take.", (on) => setOpts({ metronome: on })),
    );
  }
  if (step.kind !== "play_through") {
    toggles.push(
      toggle(
        step.wait_mode ? "Wait mode (suggested)" : "Wait mode",
        o.wait,
        false,
        step.wait_mode ? "The last 60% take fell apart: the score waits for each note or chord. A completed pass brings back timed 60%." : "The score waits for each note or chord; not graded.",
        (on) => setOpts({ wait: on }),
      ),
    );
  }
  if (toggles.length) out.push(h("div", { class: "session-toggles" }, ...toggles));

  // The ladder: step down or up, or pick a variant.
  if (step.ladder.length && step.kind !== "probe") {
    out.push(
      h("h3", {}, "Ladder"),
      h(
        "div",
        { class: "row" },
        h("button", { class: "ghost", disabled: busy || !step.can_step_down, onclick: () => void act({ action: "step_down" }) }, "‹ Step down"),
        h("button", { class: "ghost", disabled: busy || !step.can_step_up, onclick: () => void act({ action: "step_up" }) }, "Step up ›"),
      ),
      h(
        "div",
        { class: "chips ladder", role: "radiogroup", "aria-label": "Pick a variant" },
        ...step.ladder.map((l) =>
          h(
            "button",
            {
              class: "chip-toggle",
              role: "radio",
              "aria-checked": String(l.current),
              disabled: busy,
              onclick: () => !l.current && void act({ action: "choose", hands: l.hands, tempo_percent: l.tempo_percent }),
            },
            l.label,
          ),
        ),
      ),
    );
  }

  // Target tempo, inline: the plan follows.
  const tempo = (bpm: number) => void act({ action: "tempo", bpm });
  out.push(
    h("h3", {}, "Target tempo"),
    h(
      "div",
      { class: "stepper session-tempo", role: "group", "aria-label": "Target tempo" },
      h("button", { class: "stepper-button", "aria-label": "Slower target", disabled: busy || step.target_bpm <= 22, onclick: () => tempo(step.target_bpm - 2) }, "−"),
      h("output", { class: "stepper-value" }, h("strong", {}, String(step.target_bpm)), h("small", {}, "bpm")),
      h("button", { class: "stepper-button", "aria-label": "Faster target", disabled: busy || step.target_bpm >= 298, onclick: () => tempo(step.target_bpm + 2) }, "+"),
    ),
  );

  // Not now: skip for today, or archive an awkward split.
  out.push(
    h(
      "div",
      { class: "row session-escape" },
      step.phase === "closer" ? null : h("button", { class: "ghost", disabled: busy, onclick: () => void act({ action: "skip" }) }, "Next item · skip for today"),
      step.can_archive ? confirmButton("Archive segment", "Archive? Tap again", () => void act({ action: "archive" })) : null,
    ),
  );
  return out;
}

function setOpts(patch: Partial<{ metronome: boolean; wait: boolean }>) {
  const step = state.session?.step;
  if (!step) return;
  const o = state.stepOpts ?? { key: "", metronome: false, wait: step.wait_mode };
  state.stepOpts = { ...o, ...patch };
  setPhase({ kind: "ready" });
}

function toggle(label: string, on: boolean, disabled: boolean, hint: string, change: (on: boolean) => void): HTMLElement {
  return h(
    "label",
    { class: "toggle" },
    h("input", { type: "checkbox", checked: on, disabled, onchange: (e: Event) => change((e.target as HTMLInputElement).checked) }),
    h("span", {}, label, h("small", {}, hint)),
  );
}

/** After a take's report in a session: on to what the planner picks now. */
export function continueButton(): HTMLElement {
  return h("button", { class: "primary", onclick: () => void openStep(), title: "Space" }, "Continue ›");
}
