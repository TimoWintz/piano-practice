// The window has two modes over one log. Auto schedule (where it opens):
// pick a time budget, see the repertoire's health, and let the planner
// pick each step of a session. Free play: the pieces, find one and open it
// (or preview one not added yet); one piece's practice: its segments as
// tabs above the score, and a panel beside it that walks through one take:
// ready → count-in → recording → the report, where the player can correct
// the grade or the findings. A session's step uses that practice screen
// too, inside a wrapper with the time left and why the step was chosen.
// During a take the score fills the window, engraved large, under a strip
// with the count and Stop. The piano and its sounds are set in a sheet of
// their own (Settings), out of the way.
//
// What is where:
//   state.ts     what the window shows, and setPhase, the one way to move
//                through a take (phase.ts says which moves there are)
//   auto.ts      Auto schedule: the home screen and a session's wrapper
//   status.ts    pieces' practice status, archiving and restoring segments
//   library.ts   the pieces screen
//   practice.ts  the open segment, and the top bar with its tabs
//   panel.ts     the panel beside the score, before a take
//   take.ts      a take, from Record to the report
//   review.ts    the report, and the player's corrections of it
//   settings.ts, profiles.ts   the two sheets; profiles.ts also asks
//                who is practising when the window opens
//   keyboard.ts  the computer keyboard as a piano, and the window's keys
//   dom.ts, storage.ts         helpers

import "@fontsource-variable/nunito";
import "./style.css";
import { backend } from "./api";
import { recordInSession, refreshHome } from "./auto";
import { $ } from "./dom";
import { initKeyboard } from "./keyboard";
import { refreshLibrary } from "./library";
import { renderPanel } from "./panel";
import { saved } from "./phase";
import { chooseAtStart, closeProfiles } from "./profiles";
import { onMark, onSpot } from "./review";
import { ScoreView } from "./score";
import { closeSettings, loadPorts } from "./settings";
import { fail, initScore, setPhase, setScreen, state } from "./state";
import { onCaptureEvent, onSaved } from "./take";

async function main() {
  // During a take the score has the window's width, less its margins.
  const score = new ScoreView($("score"), () => $("app").clientWidth - ($("stage").clientWidth - $("score").clientWidth));
  score.onSpot = onSpot;
  score.onMark = onMark;
  initScore(score);
  // A tap on the dimmed window around the sheet closes it.
  $("settings").addEventListener("click", (e) => e.target === e.currentTarget && closeSettings());
  $("profiles").addEventListener("click", (e) => e.target === e.currentTarget && closeProfiles());
  try {
    state.api = await backend();
  } catch (e) {
    fail(e);
    return;
  }
  await state.api.onTake({
    event: onCaptureEvent,
    saved: (s) => {
      const p = saved(state.phase);
      if (p !== state.phase) setPhase(p);
      // In a session the planner hears of it while the report shows.
      recordInSession(s.take_id);
      onSaved(s);
    },
    error: (m) => {
      setPhase({ kind: "ready" });
      fail(m);
    },
  });
  initKeyboard();
  // The app opens on Auto schedule.
  setScreen("auto");
  renderPanel();
  void loadPorts();
  try {
    // First, so that the segment last opened is looked up in the right
    // profile; the pieces still load without it.
    state.profiles = await state.api.profiles();
  } catch (e) {
    fail(e);
  }
  // More than one player on this computer: ask who it is before loading
  // their pieces.
  await chooseAtStart();
  try {
    await refreshLibrary();
  } catch (e) {
    fail(e);
  }
  await refreshHome();
}

void main();
