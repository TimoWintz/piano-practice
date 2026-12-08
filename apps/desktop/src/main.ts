// The window has two screens. The pieces: find one, and open it (or preview
// one not added yet). One piece's practice: its segments as tabs above the
// score, and a panel beside it that walks through one take:
// ready → count-in → recording → the report, where the player can correct
// the grade or the findings.
// During a take the score fills the window, engraved large, under a strip
// with the count and Stop. The piano and its sounds are set in a sheet of
// their own (Settings), out of the way.
//
// What is where:
//   state.ts     what the window shows, and setPhase, the one way to move
//                through a take (phase.ts says which moves there are)
//   library.ts   the pieces screen
//   practice.ts  the open segment, and the top bar with its tabs
//   panel.ts     the panel beside the score, before a take
//   take.ts      a take, from Record to the report
//   review.ts    the report, and the player's corrections of it
//   settings.ts, profiles.ts   the two sheets
//   keyboard.ts  the computer keyboard as a piano, and the window's keys
//   dom.ts, storage.ts         helpers

import "@fontsource-variable/nunito";
import "./style.css";
import { backend } from "./api";
import { $ } from "./dom";
import { initKeyboard } from "./keyboard";
import { refreshLibrary, renderLibrary } from "./library";
import { renderPanel } from "./panel";
import { closeProfiles } from "./profiles";
import { onMark, onSpot } from "./review";
import { ScoreView } from "./score";
import { closeSettings, loadPorts } from "./settings";
import { fail, initScore, setPhase, state } from "./state";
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
      if (state.phase.kind === "starting" || state.phase.kind === "recording") setPhase({ kind: "saving", notices: state.phase.kind === "recording" ? state.phase.notices : [] });
      onSaved(s);
    },
    error: (m) => {
      setPhase({ kind: "ready" });
      fail(m);
    },
  });
  initKeyboard();
  renderLibrary();
  renderPanel();
  void loadPorts();
  try {
    // First, so that the segment last opened is looked up in the right
    // profile; the pieces still load without it.
    state.profiles = await state.api.profiles();
  } catch (e) {
    fail(e);
  }
  try {
    await refreshLibrary();
  } catch (e) {
    fail(e);
  }
}

void main();
