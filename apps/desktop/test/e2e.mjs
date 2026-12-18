// End-to-end check of the window in a browser, against the mock backend:
// `npm run dev` in one terminal, then `node test/e2e.mjs [screenshot-dir]`.
// It records a take, checks the report colours the right notes, and corrects
// the report: the grade, a finding, and a slip placed by clicking the score.
// Then an Auto-schedule session: the home, a skip, a tempo change, wait
// mode, the closer, and a session that runs dry with extras.

import { mkdirSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";

// Playwright is not a dependency of the app; use the one installed globally.
const { chromium } = createRequire(import.meta.url)("playwright");

const url = process.env.URL ?? "http://localhost:1420/";
const shots = process.argv[2];
if (shots) mkdirSync(shots, { recursive: true });

const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1400, height: 900 }, deviceScaleFactor: shots ? 2 : 1 });
const errors = [];
page.on("pageerror", (e) => errors.push(String(e)));
page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
const check = (ok, what) => {
  if (!ok) throw new Error(`failed: ${what}`);
  console.log(`ok   ${what}`);
};
const shot = async (name, p = page) => shots && (await p.screenshot({ path: `${shots}/${name}.png` }));

// Log every sound the window starts: [time, frequency].
const logSounds = () => {
  window.sounds = [];
  const start = OscillatorNode.prototype.start;
  OscillatorNode.prototype.start = function (...args) {
    window.sounds.push([performance.now(), this.frequency.value]);
    return start.apply(this, args);
  };
};
// Open a piece from the pieces screen, and one of its segments from the tabs.
const openSegment = async (p, piece, bars, click = (l) => l.click()) => {
  // The window opens on Auto schedule: pieces are opened in Free play.
  if (await p.locator("#auto").isVisible()) await click(p.locator("#auto").getByRole("radio", { name: "Free play" }));
  if (await p.locator("#topbar .back").isVisible()) await click(p.getByRole("button", { name: "‹ Pieces" }));
  await click(p.getByRole("button", { name: new RegExp(`^Open ${piece}`) }));
  await p.waitForSelector("#topbar h2");
  if (bars) {
    const tab = p.locator("#topbar .tab", { hasText: bars });
    if ((await tab.getAttribute("aria-pressed")) !== "true") await click(tab);
    await p.waitForFunction((b) => document.querySelector("#topbar .seg-line")?.textContent.startsWith(b), bars);
  }
  await p.waitForSelector("#score g.measure");
};
await page.addInitScript(logSounds);
// Note whenever the list says nothing matches: with no filter on, it never
// should, not even for a moment while the library is fetched again.
await page.addInitScript(() => {
  window.emptyLists = 0;
  new MutationObserver((records) => {
    for (const r of records) for (const n of r.addedNodes) if (n.classList?.contains("empty")) window.emptyLists++;
  }).observe(document, { childList: true, subtree: true });
});
await page.goto(url);
await page.waitForSelector("#auto h2");
check((await page.locator("#auto").isVisible()) && !(await page.locator("#score").isVisible()), "the window opens on Auto schedule, without a score");
await openSegment(page, "The Reaper", "Bars 5–8");
check((await page.locator("#score .band").count()) === 4, "bars 5–8 are shaded");
check(await page.getByText("RH D4 B4 · LH G3").isVisible(), "the cue names the first notes");
check(!(await page.locator("#library").isVisible()), "a piece's practice hides the pieces");
await shot("1-ready");

// Stop at once, while the score is still being engraved large: no take.
const takesAsked = await page.evaluate(() => {
  const before = window.lastTake;
  document.querySelector("#panel .record").click();
  document.querySelector("#panel .stop").click();
  return before;
});
await page.waitForTimeout(1500);
check(
  (await page.locator("#panel .record").isVisible()) && !(await page.locator(".count .beat").count()) && (await page.evaluate(() => window.lastTake)) === takesAsked,
  "Stop before the take starts goes back without recording",
);

// Record: count-in, then the take ends by itself.
const scoreWidth = await page.locator("#score").evaluate((e) => e.clientWidth);
const staffHeight = () => page.locator('#score g.measure[data-n="5"]').evaluate((m) => m.querySelector("g.staff").getBoundingClientRect().height);
const normalStaff = await staffHeight();
// The score as engraved before the take, to see it is kept, not engraved again.
await page.locator("#score .pages").evaluate((p) => (p.dataset.before = "take"));
await page.evaluate(() => (window.mockReviews = { delayMs: 0, failNext: false, calls: [] }));
await page.keyboard.press("Space");
await page.waitForSelector(".count .beat.now");
// The strip is made once a take: Stop stays the same button throughout.
await page.locator("#panel .stop").evaluate((b) => (b.dataset.kept = "1"));
check(!(await page.locator("#topbar").isVisible()), "during a take the top bar is hidden");
check((await page.locator("#score").evaluate((e) => e.clientWidth)) > scoreWidth + 300, "and the score takes the window's width");
check((await staffHeight()) > normalStaff * 1.4, "engraved larger");
const barsShown = () => page.locator("#score g.measure").evaluateAll((ms) => ms.map((m) => m.getAttribute("data-n")).join(","));
check((await barsShown()) === "5,6,7,8", "with the segment's bars only");
await shot("2-count-in");
// The bar being played is marked on the score and named in the panel.
const nowBar = () => page.locator("#score .now-bar").evaluate((r) => r.closest("g.measure").getAttribute("data-n"));
await page.waitForSelector("#score .now-bar");
check((await nowBar()) === "5" && (await page.locator(".bar-label").textContent()) === "Bar 5", "bar 5 is marked when the segment starts");
await shot("2b-bar-5");
await page.waitForFunction(() => document.querySelector(".bar-label")?.textContent === "Bar 6");
check((await nowBar()) === "6" && (await page.locator("#score .now-bar").count()) === 1, "the mark moves on to bar 6");
check((await page.locator('#panel .stop[data-kept="1"]').count()) === 1, "the strip above the score is updated in place");
// Nobody presses Stop: the take ends after bar 8, and the report comes at once.
await page.waitForSelector(".verdict", { timeout: 15000 });
check(!(await page.locator("#score .now-bar").count()), "the mark is gone once the take ends");
check(await page.locator("#topbar").isVisible(), "and the top bar is back");
check((await staffHeight()) < normalStaff * 1.05 && (await page.locator("#score g.measure").count()) > 8, "with the whole score at its usual size");
check((await page.locator('#score .pages[data-before="take"]').count()) === 1, "as engraved before the take, not engraved again");
await page.waitForSelector("text=Anything wrong? Correct a finding below, or report the take and give your own grade.");
check((await page.evaluate(() => window.mockReviews.calls.length)) === 0, "a report left alone saves no review");
check(!(await page.locator("#score.picking").count()), "the score takes no slips until asked");

// Report.
check((await page.locator(".verdict-grade").textContent()) === "Again", "the evaluator's grade is shown");
check((await page.locator("#score g.note.n-wrong").count()) === 1, "one note is coloured wrong");
check((await page.locator("#score g.note.n-missed").count()) === 1, "one note is coloured missed");
check((await page.locator("#score .marker-extra").count()) === 1, "the extra note has a marker");
check((await page.locator("#score .marker-hesitation").count()) === 1, "the hesitation has a marker");
const wrongBar = await page.locator("#score g.note.n-wrong").evaluate((n) => n.closest("g.measure").getAttribute("data-n"));
check(wrongBar === "6", "the wrong note is in bar 6");
// A coloured note explains itself without a tooltip: its finding lights up.
const wrongHead = await page.locator("#score g.note.n-wrong").boundingBox();
await page.mouse.click(wrongHead.x + wrongHead.width / 2, wrongHead.y + wrongHead.height / 2);
check(await page.locator("#panel .finding-wrong_note.lit").count() === 1, "clicking a coloured note lights its finding in the report");
await page.locator(".finding-hesitation").click();

// Corrections, each saved at once: the grade, a finding that was not a
// mistake, and a slip the evaluator missed.
await page.getByRole("button", { name: "Report", exact: true }).click();
await page.getByRole("radio", { name: /Hard/ }).click();
await page.waitForSelector("text=you would give it Hard");
check(true, "a grade given in the report is saved as a correction");
await page.getByLabel("Comment").fill("The pause in bar 4 was a page turn.");
await page.getByRole("button", { name: "Save report" }).click();
await page.waitForSelector(".report-saved");
check(
  await page.evaluate(() => window.mockReports?.length === 1 && window.mockReports[0].comment === "The pause in bar 4 was a page turn."),
  "the report is saved with the comment",
);
check(await page.locator(".report-saved code").textContent().then((t) => t.includes("/reports/take-")), "and the window says where");
check(await page.getByRole("button", { name: "Open folder" }).isVisible(), "with a way to open its folder");
await shot("3a-report-dialog");
await page.getByRole("button", { name: "Close", exact: true }).click();
await page.locator("#panel li:has(.finding-hesitation) .dispute").click();
await page.waitForSelector("#panel li.disputed .finding-hesitation");
check((await page.locator("#panel li:has(.finding-hesitation) .dispute").getAttribute("aria-pressed")) === "true", "a finding can be marked as not a mistake");
await page.getByRole("button", { name: "Missed a slip?" }).click();
check((await page.locator("#score.picking").count()) === 1, "asked for a missed slip, the score takes one");
await page.getByRole("radio", { name: "Wrong note", exact: true }).click();
const bar7 = page.locator("#score g.measure").nth(6);
const head = await bar7.locator("g.staff").first().locator("g.note").first().boundingBox();
await page.mouse.click(head.x + head.width / 2, head.y + head.height * 0.8);
check(await page.getByText(/Wrong note, bar 7 beat/).isVisible(), "a clicked note becomes a missed slip at its bar and beat");
await page.getByRole("radio", { name: "Stop", exact: true }).click();
const bar8 = page.locator("#score g.measure").nth(7);
const box = await bar8.boundingBox();
await page.mouse.click(box.x + box.width * 0.5, box.y + box.height * 0.9);
check(await page.getByText(/Stop, bar 8/).isVisible(), "a click in a bar places a slip there");
const bar12 = await page.locator("#score g.measure").nth(11).boundingBox();
await page.mouse.click(bar12.x + bar12.width / 2, bar12.y + bar12.height / 2);
check(await page.getByText("Bar 12 is not part of this segment.").isVisible(), "bars outside the segment are refused");
await shot("3-review");
await page.getByRole("button", { name: `Remove Stop, bar 8` }).click();
check(!(await page.getByText(/Stop, bar 8/).count()), "a missed slip can be removed");
await page.getByRole("button", { name: "Done adding" }).click();
check(!(await page.locator("#score.picking").count()), "and the score stops taking slips");
await shot("4-report");

// The tempo along the take, and how far each onset was from a steady pulse.
check(await page.getByRole("heading", { name: "Tempo" }).isVisible(), "the report shows the tempo");
const chart = page.locator("#panel svg.tempo-chart");
check((await chart.locator(".tempo-line").count()) >= 1 && (await chart.locator(".onset").count()) > 10, "with a tempo line and a dot per onset");
check((await chart.locator(".onset.worst").count()) === 1, "the most uneven onset is ringed");
check(await page.getByText(/^Onsets .*Easy (needs|allows)/).isVisible(), "evenness is told against what Easy allows");
await page.getByRole("button", { name: /^Most uneven: bar/ }).click();
check((await page.locator("#score g.note.flash").count()) === 1, "the most uneven onset can be shown on the score");
await page.evaluate(() => document.querySelectorAll("#score g.note.flash").forEach((n) => n.classList.remove("flash")));
await chart.locator(".onset[tabindex='0']").first().focus();
await page.keyboard.press("Enter");
check((await page.locator("#score g.note.flash").count()) === 1, "an onset of the chart can be reached and pressed from the keyboard");

// The corrections come back with the take.
await page.getByRole("button", { name: "Done", exact: true }).click();
await page.locator("#panel .take").first().click();
await page.waitForSelector(".verdict");
await page.waitForSelector("text=you would give it Hard");
check((await page.locator("#panel li.disputed .finding-hesitation").count()) === 1, "a reopened take shows its disputed finding");
check(await page.getByText(/Wrong note, bar 7 beat/).isVisible(), "and its missed slip");

// Corrections made while a save is on its way go in the next save, in order;
// a save that fails puts the corrections back as they were last saved.
await page.evaluate(() => (window.mockReviews = { delayMs: 300, failNext: false, calls: [] }));
await page.locator("#panel li:has(.finding-wrong_note) .dispute").click();
await page.locator("#panel li:has(.finding-missed_note) .dispute").click();
check(await page.getByText("Saving your corrections…").isVisible(), "a save on its way says so");
await page.waitForSelector("text=Your corrections are saved");
const calls = await page.evaluate(() => window.mockReviews.calls);
check(calls.length === 2 && calls[1].length === 3 && calls[0].length === 2, `two quick corrections are saved one after the other (${JSON.stringify(calls)})`);
await page.evaluate(() => (window.mockReviews.failNext = true));
await page.locator("#panel li:has(.finding-extra_note) .dispute").click();
await page.waitForSelector("#error:not([hidden])");
check((await page.locator("#panel li:has(.finding-extra_note) .dispute").getAttribute("aria-pressed")) === "false", "a failed save puts the correction back");
check((await page.locator("#panel li.disputed").count()) === 3, "and keeps the ones that were saved");
await page.locator("#error").getByRole("button", { name: "Dismiss" }).click();
await page.evaluate(() => (window.mockReviews = undefined));

// A repeat: the error on the second pass is coloured and says which pass.
await openSegment(page, "Repeat study");
await page.waitForSelector("#score .band");
check(!(await page.getByLabel("Cold attempt").isVisible()), "the take's options are folded away");
await page.getByText("Take options").click();
// The options show their own state: the panel is not drawn anew under them.
await page.locator("#panel .options").evaluate((d) => (d.dataset.kept = "1"));
await page.getByLabel("Cold attempt").uncheck();
check((await page.locator("#options-summary").textContent()).includes("practice"), "the folded options say what they are");
// The tempo has no field to type in: − and + step it, and it can go back.
const tempo = page.getByRole("group", { name: "Tempo" });
const target = Number(await tempo.locator("strong").textContent());
check(!(await page.getByRole("button", { name: `Back to ${target}` }).isVisible()), "at the target tempo there is nothing to reset");
await tempo.getByRole("button", { name: "Faster" }).click();
await tempo.getByRole("button", { name: "Faster" }).click();
await tempo.getByRole("button", { name: "Slower" }).click();
check(Number(await tempo.locator("strong").textContent()) === target + 2, `the tempo steps by 2 (${target} → ${target + 2})`);
check((await page.locator("#options-summary").textContent()).startsWith(`${target + 2} bpm (target ${target})`), "and the summary follows it");
await page.getByRole("button", { name: `Back to ${target}` }).click();
check(Number(await tempo.locator("strong").textContent()) === target, "and goes back to the target");
await tempo.getByRole("button", { name: "Faster" }).click({ delay: 1000 });
const held = Number(await tempo.locator("strong").textContent());
check(held >= target + 6, `holding + keeps stepping (${held})`);
await page.getByRole("button", { name: `Back to ${target}` }).click();
await tempo.getByRole("button", { name: "Faster" }).click();
// The count-in is a row of buttons.
const countIn = page.getByRole("radiogroup", { name: "Count-in" });
await countIn.getByRole("radio", { name: "Two bars" }).click();
check((await countIn.getByRole("radio", { name: "Two bars" }).getAttribute("aria-checked")) === "true", "the count-in is chosen with a button");
check((await page.locator('#panel .options[data-kept="1"]').count()) === 1, "and the options change in place");
await countIn.getByRole("radio", { name: "One bar" }).click();
await page.getByRole("button", { name: "Record" }).click();
check((await page.evaluate(() => window.lastTake)).tempo === target + 2, "the take is recorded at the stepped tempo");
// The whole piece would take a minute: stop it once it is under way.
await page.waitForSelector(".bar-now");
await page.getByRole("button", { name: "Stop" }).click();
await page.waitForSelector(".verdict", { timeout: 15000 });
const title = await page.locator("#score g.note.n-wrong title").textContent();
check(title === "pass 2: played G4 instead of F4", `the second-pass error names its pass (${title})`);
await shot("5-repeat");

// The computer keyboard: a piano at the bottom that sounds at any time, and
// whose notes are recorded only during a take.
const lastSound = () => page.evaluate(() => window.sounds[window.sounds.length - 1]?.[1]);
const hz = (p) => 440 * 2 ** ((p - 69) / 12);
await openSegment(page, "The Reaper", "Bars 5–8");
check(!(await page.getByRole("radiogroup", { name: "MIDI input" }).count()), "the piano's settings are out of the way");
await page.getByRole("button", { name: "Settings" }).click();
check(!(await page.locator("#keyboard").isVisible()), "no piano at the bottom before keyboard mode");
check(await page.getByRole("radiogroup", { name: "MIDI input" }).getByRole("radio", { name: "Digital Piano MIDI 1" }).isVisible(), "the MIDI ports are buttons in Settings");
await page.getByLabel("Computer keyboard instead of the piano").check();
check(await page.locator("#keyboard").isVisible(), "keyboard mode shows a piano at the bottom");
await page.keyboard.press("Escape");
check(!(await page.locator("#settings").isVisible()), "Escape closes Settings");
check((await page.locator("#keyboard .pkey").count()) === 88, "it has 88 keys");
check((await page.locator("#keyboard .pkey.reach").count()) === 29, "29 of them are on the computer keyboard");
const range = await page.locator("#keyboard-range").textContent();
const zKey = page.locator("#keyboard .pkey.reach").first();
const zPitch = Number(await zKey.getAttribute("data-pitch"));
check((await zKey.textContent()).startsWith("Z"), `the lowest one is labelled with its letter (${await zKey.textContent()})`);
await page.locator("body").click({ position: { x: 600, y: 400 } });
await page.evaluate(() => (window.sounds = []));
await page.keyboard.down("z");
check(await zKey.evaluate((k) => k.classList.contains("down")), "a pressed key lights up");
check(Math.abs((await lastSound()) - hz(zPitch)) < 0.01, "and sounds outside a take");
await page.keyboard.up("z");
check(!(await zKey.evaluate((k) => k.classList.contains("down"))), "and goes dark on release");
await page.keyboard.press("ArrowRight");
check((await page.locator("#keyboard-range").textContent()) !== range, `the arrows move the letters (${range})`);
await page.keyboard.press("ArrowLeft");
await page.getByRole("button", { name: "Letters an octave higher" }).click();
check((await page.locator("#keyboard-range").textContent()) !== range, "so do the buttons above the keys");
await page.getByRole("button", { name: "Letters an octave lower" }).click();
check((await page.locator("#keyboard-range").textContent()) === range, "both ways");
await page.locator('#keyboard .pkey[data-pitch="69"]').click();
check(Math.abs((await lastSound()) - 440) < 0.01, "the mouse plays a key");
check((await page.evaluate(() => window.playedKeys ?? [])).length === 0, "nothing is recorded outside a take");

check(await page.getByText("You will play on the computer keyboard").isVisible(), "the keyboard setting is visible before recording");
await page.evaluate(() => (window.sounds = []));
await page.getByRole("button", { name: "Record" }).click();
await page.waitForSelector(".bar-now");
const clicks = await page.evaluate(() => window.sounds.map((x) => x[1]));
check(clicks.length >= 4 && clicks.every((f) => f === 2000 || f === 1500), `the count-in clicks sound in the window (${clicks})`);
check((await page.locator("#keyboard-range").textContent()).includes("recording"), "the piano says it is recording");
await page.keyboard.down("z");
await page.keyboard.up("z");
await shot("6-keyboard");
const played = await page.evaluate(() => window.playedKeys);
check(played.length === 2 && played[0][0] === 0x90 && played[1][0] === 0x80 && played[0][1] === zPitch && played[1][1] === zPitch, `during a take a key is recorded on and off (${JSON.stringify(played)})`);
check(Math.abs((await lastSound()) - hz(zPitch)) < 0.01, "and heard");
// The preview has no take left for these bars, so stopping ends in an error.
await page.getByRole("button", { name: "Stop" }).click();
await page.waitForFunction(() => !document.querySelector("#keyboard-range").textContent.includes("recording"));
await page.keyboard.down("z");
await page.keyboard.up("z");
check((await page.evaluate(() => window.playedKeys.length)) === 2, "after the take keys are heard but not recorded");

// Hand and tempo variants: two rows of buttons; the right hand at 60%
// greys the left hand's notes and names itself in the heading.
const handsRow = page.getByRole("radiogroup", { name: "Hands" });
const speedRow = page.getByRole("radiogroup", { name: "Speed" });
check((await handsRow.getByRole("radio").count()) === 3 && (await speedRow.getByRole("radio").count()) === 3, "bars 5–8 come in three hands by three speeds");
check((await page.locator("#score g.other-hand").count()) === 0, "both hands: no notes are greyed");
await handsRow.getByRole("radio", { name: "Right hand" }).click();
await page.waitForFunction(() => document.querySelector(".seg-line")?.textContent.includes("Right hand"));
await speedRow.getByRole("radio", { name: "60%" }).click();
await page.waitForFunction(() => document.querySelector(".seg-line")?.textContent.includes("60%"));
await page.waitForSelector("#score g.note.other-hand");
const heading = await page.locator(".seg-line").textContent();
check(heading.includes("Right hand · 60% tempo · 6/8 · target 60 bpm"), `the heading names the variant (${heading})`);
check(await page.getByText("RH D4 B4", { exact: true }).isVisible(), "the cue names the right hand's first notes only");
const staves = await page.locator("#score g.measure").nth(5).evaluate((m) =>
  [...m.querySelectorAll("g.staff")].map((s) => [s.querySelectorAll("g.note").length, s.querySelectorAll("g.note.other-hand").length]),
);
check(staves[0][1] === 0 && staves[1][0] > 0 && staves[1][1] === staves[1][0], `the left hand's notes are greyed, the right's are not (${JSON.stringify(staves)})`);
check(
  (await handsRow.getByRole("radio", { name: "Right hand" }).getAttribute("aria-checked")) === "true" &&
    (await speedRow.getByRole("radio", { name: "60%" }).getAttribute("aria-checked")) === "true",
  "the rows mark the open variant",
);
await page.locator("#topbar .tab", { hasText: "Bars 1–4" }).click();
await page.waitForFunction(() => document.querySelector(".seg-line")?.textContent.startsWith("Bars 1–4"));
check((await page.locator(".seg-line").textContent()).includes("Right hand · 60% tempo"), "another segment's tab keeps the hands and speed");
await shot("7-variant");

// Finding a piece: search, a tag, a level; the choice survives a reload.
await page.getByRole("button", { name: "‹ Pieces" }).click();
check(await page.getByRole("button", { name: /^Back to The Reaper/ }).isVisible(), "the pieces offer the way back to the open one");
const titles = () => page.locator("#library-list .piece-title").allTextContents();
const search = page.getByRole("searchbox", { name: "Search pieces" });
await search.fill("BARTOK");
check((await titles()).join() === "Süssünk, süssünk valamit, For Children book 1 no. 1", "the search ignores case and accents");
check((await page.locator("#library-count").textContent()).startsWith("1 of"), "the list says how many pieces match");
await page.getByRole("button", { name: "Clear the search" }).click();
check((await search.inputValue()) === "" && (await titles()).length > 3, "a button clears the search");
check(!(await page.getByRole("button", { name: "Clear the search" }).isVisible()), "and hides with nothing to clear");
check(!(await page.locator("#library-tags").isVisible()), "the filters are folded away");
await page.getByRole("button", { name: "Filters" }).click();
await page.locator("#library-tags .tag-toggle", { hasText: "chords" }).click();
await page.getByRole("button", { name: "Level 2", exact: true }).click();
check((await titles()).join() === "Melody, Album for the Young op. 68 no. 1", "a tag and a level narrow the list");
check((await page.locator("#library-filters-count").textContent()) === "2", "the Filters button counts them");
await shot("8-filter");
await page.reload();
// It opens on Auto schedule again; the pieces are in Free play.
await page.locator("#auto").getByRole("radio", { name: "Free play" }).click();
await page.waitForSelector("#library-list .piece");
check((await titles()).length === 1 && (await page.locator('.level-toggle[data-level="2"]').getAttribute("aria-pressed")) === "true", "the filter is kept");
await page.getByRole("button", { name: "Show all" }).click();
check((await titles()).length > 3, "Show all clears it");
await page.getByRole("button", { name: "Filters" }).click();
await page.getByRole("radiogroup", { name: "Order" }).getByRole("radio", { name: "Title" }).click();
check((await titles())[0].startsWith("Melody"), "the pieces sort by title");

// Previewing a piece before adding it: its score, its segments, then add.
await page.getByRole("button", { name: /^Preview Süssünk/ }).click();
await page.waitForFunction(() => document.querySelectorAll("#score g.measure").length === 24);
check((await page.locator("#topbar h2").textContent()).startsWith("Süssünk"), "the preview shows the piece's score");
check((await page.locator("#topbar").textContent()).includes("Preview · Béla Bartók · level 2 · 2/4"), "the heading says it is a preview");
check(!(await page.locator("#score .band").count()), "nothing is shaded at first");
check(!(await page.locator("#panel .record").count()), "a preview cannot be recorded");
await page.locator("#topbar").getByRole("button", { name: /Bars 5–8/ }).click();
await page.waitForFunction(() => document.querySelectorAll("#score .band").length === 4);
const shaded = await page.locator("#score .band").evaluateAll((rs) => rs.map((r) => r.closest("g.measure").getAttribute("data-n")));
check(shaded.join() === "5,6,7,8", `a segment of the preview is shaded (${shaded})`);
check(await page.getByRole("button", { name: "Add this piece and open bars 5–8" }).isVisible(), "the add button says where it goes next");
await shot("9-preview");
await page.getByRole("button", { name: "Add this piece and open bars 5–8" }).click();
// The stand-in backend gives an added piece no segments: back to the pieces.
await page.waitForSelector("#library", { state: "visible" });
check(!(await page.getByRole("button", { name: /^Preview Süssünk/ }).count()) && (await page.getByRole("button", { name: /^Open Süssünk/ }).count()) === 1, "an added piece opens instead of previewing");
// From a preview to a segment: the heading and the pieces follow.
await page.getByRole("button", { name: /^Preview Melody/ }).click();
await page.waitForFunction(() => document.querySelector("#topbar")?.textContent.includes("Preview · Robert Schumann"));
await openSegment(page, "The Reaper", "Bars 1–4");
check(!(await page.locator("#topbar").textContent()).includes("Preview"), "opening a segment leaves the preview's heading");
await page.getByRole("button", { name: "‹ Pieces" }).click();
check((await page.locator("#library-list .piece.open").allTextContents()).every((t) => t.startsWith("The Reaper")), "and the pieces mark the open one");

// A touchscreen: taps, a finger's tolerance on the score, and several
// fingers on the piano at once.
const touch = await browser.newPage({ viewport: { width: 1180, height: 820 }, hasTouch: true, deviceScaleFactor: shots ? 2 : 1 });
await touch.addInitScript(logSounds);
touch.on("pageerror", (e) => errors.push(String(e)));
touch.on("console", (m) => m.type() === "error" && errors.push(m.text()));
const tap = async (locator) => {
  await locator.scrollIntoViewIfNeeded();
  const b = await locator.boundingBox();
  await touch.touchscreen.tap(b.x + b.width / 2, b.y + b.height / 2);
};
await touch.goto(url);
await openSegment(touch, "The Reaper", "Bars 5–8", tap);
await tap(touch.getByText("Take options"));
const tTempo = touch.getByRole("group", { name: "Tempo" });
const tTarget = Number(await tTempo.locator("strong").textContent());
await tap(tTempo.getByRole("button", { name: "Faster" }));
check(Number(await tTempo.locator("strong").textContent()) === tTarget + 2, "a tap on + steps the tempo once");
await tap(touch.getByRole("button", { name: `Back to ${tTarget}` }));
await tap(touch.getByRole("button", { name: "Record" }));
await touch.waitForSelector(".verdict", { timeout: 15000 });
await tap(touch.getByRole("button", { name: "Missed a slip?" }));
await tap(touch.getByRole("radio", { name: "Wrong note", exact: true }));
// A finger lands beside the first beat, further off than a mouse may miss
// by: a point in bar 6, 18 to 28 px from it, where it is still the nearest.
const spot = await touch.evaluate(() => {
  const m = document.querySelectorAll("#score g.measure")[5];
  const notes = [...m.querySelectorAll("g.note")];
  const first = m.querySelector("g.staff g.note");
  const r = first.getBoundingClientRect();
  const bar = m.getBoundingClientRect();
  const dist = (el, x, y) => {
    const r = el.getBoundingClientRect();
    return Math.hypot(Math.max(r.left - x, 0, x - r.right), Math.max(r.top - y, 0, y - r.bottom));
  };
  const cx = (r.left + r.right) / 2, cy = (r.top + r.bottom) / 2;
  for (let d = 18; d <= 40; d += 2) {
    for (let a = 0; a < 360; a += 15) {
      const x = cx + d * Math.cos((a * Math.PI) / 180), y = cy + d * Math.sin((a * Math.PI) / 180);
      if (x < bar.left || x > bar.right || y < bar.top || y > bar.bottom) continue;
      const own = dist(first, x, y);
      if (own < 18 || own > 28) continue;
      // Notes engraved in the same column (a chord, the other hand) share its beat.
      const sameBeat = (n) => Math.abs(n.getBoundingClientRect().left - r.left) < 2;
      if (notes.every((n) => sameBeat(n) || dist(n, x, y) > own + 1)) return { x, y };
    }
  }
  return null;
});
check(spot !== null, "there is a spot near the first note of bar 6 to tap");
await touch.touchscreen.tap(spot.x, spot.y);
check(await touch.getByText("Wrong note, bar 6 beat 1").isVisible(), "a tap near a note places the slip on it");
await tap(touch.getByRole("button", { name: /^Remove Wrong note/ }));
check(!(await touch.getByText("Wrong note, bar 6 beat 1").count()), "and the slip's button removes it");
await tap(touch.getByRole("button", { name: "Done adding" }));
await tap(touch.getByRole("button", { name: "Done", exact: true }));
await tap(touch.getByRole("button", { name: "Settings" }));
await tap(touch.getByText("Computer keyboard instead of the piano"));
check(await touch.locator("#keyboard").isVisible(), "a tap on the switch's label turns keyboard mode on");
await tap(touch.getByRole("button", { name: "Done" }));
check(!(await touch.locator("#settings").isVisible()), "Done closes Settings");
await shot("10-touch", touch);
await touch.evaluate(() => (window.sounds = []));
await tap(touch.locator('#keyboard .pkey[data-pitch="69"]'));
check(Math.abs((await touch.evaluate(() => window.sounds.at(-1)?.[1])) - 440) < 0.01, "a tap on a key sounds it");
// Two fingers: two keys sound together; one slides to the next key.
const fingers = await touch.evaluate(() => {
  const key = (p) => document.querySelector(`#keyboard .pkey[data-pitch="${p}"]`);
  const at = (p) => {
    const r = key(p).getBoundingClientRect();
    return { clientX: r.left + r.width / 2, clientY: r.bottom - 10 };
  };
  const send = (type, id, p, target = key(p)) =>
    target.dispatchEvent(new PointerEvent(type, { pointerId: id, pointerType: "touch", isPrimary: id === 1, bubbles: true, cancelable: true, ...at(p) }));
  const down = () => [...document.querySelectorAll("#keyboard .pkey.down")].map((k) => Number(k.dataset.pitch));
  const out = {};
  window.sounds = [];
  send("pointerdown", 1, 60);
  send("pointerdown", 2, 64);
  out.both = down();
  send("pointermove", 2, 65, key(64));
  out.slid = down();
  send("pointerdown", 3, 60);
  send("pointerup", 1, 60);
  out.shared = down();
  send("pointerup", 2, 65);
  send("pointerup", 3, 60);
  out.none = down();
  out.sounds = window.sounds.length;
  return out;
});
check(fingers.both.join() === "60,64", `two fingers hold two keys (${fingers.both})`);
check(fingers.slid.join() === "60,65", `a finger slides onto the next key (${fingers.slid})`);
check(fingers.shared.join() === "60,65", `a key two fingers hold sounds on when one of them lifts (${fingers.shared})`);
check(fingers.none.length === 0 && fingers.sounds === 3, `all keys lift, and three notes sounded (${fingers.sounds})`);
// The C labels on the keys keep their small size beside the octave buttons,
// and Take options still shows its disclosure triangle.
check((await touch.locator('#keyboard .pkey[data-pitch="60"] .octave').evaluate((e) => getComputedStyle(e).fontSize)) === "12px", "the keys' C labels stay small");
check((await touch.locator(".options summary").evaluate((e) => getComputedStyle(e).display)) === "list-item", "the options summary keeps its triangle");
// In a narrower window the panel narrows, and the tempo still fits.
await touch.setViewportSize({ width: 1024, height: 768 });
await touch.waitForFunction(() => document.querySelector("#panel").clientWidth < 340);
const fit = await touch.evaluate(() => {
  const panel = document.querySelector("#panel");
  const stepper = document.querySelector(".stepper").getBoundingClientRect();
  return { scroll: panel.scrollWidth, width: panel.clientWidth, right: stepper.right, edge: panel.getBoundingClientRect().right };
});
check(fit.scroll <= fit.width && fit.right <= fit.edge, `the tempo stepper fits a narrow panel (${JSON.stringify(fit)})`);
await shot("11-narrow", touch);
await touch.close();

// Profiles: each player has the pieces they added, and their own takes.
const prof = await browser.newPage({ viewport: { width: 1280, height: 800 }, deviceScaleFactor: shots ? 2 : 1 });
prof.on("pageerror", (e) => errors.push(String(e)));
prof.on("console", (m) => m.type() === "error" && errors.push(m.text()));
await prof.goto(url);
await prof.locator("#auto").getByRole("radio", { name: "Free play" }).click();
await prof.waitForSelector("#library-list .piece");
const profileButton = prof.locator("#library .profile-open");
const pieceButtons = async (verb) => (await prof.locator("#library-list .piece").evaluateAll((ps) => ps.map((p) => p.getAttribute("aria-label")))).filter((l) => l.startsWith(verb));
check((await profileButton.textContent()).includes("Default"), "the pieces say whose they are");
const defaultAdded = await pieceButtons("Open");
check(defaultAdded.some((l) => l.includes("Reaper")), "the first profile has its pieces");
await profileButton.click();
const sheet = prof.locator("#profiles .sheet");
check(await sheet.isVisible(), "the profile button opens Profiles");
check((await sheet.locator(".profile").count()) === 1 && (await sheet.locator(".profile.open").textContent()).includes("Default"), "there is one profile at first, open");
await sheet.getByRole("button", { name: "+ New profile" }).click();
check(await prof.locator("#profile-name-input").evaluate((e) => e === document.activeElement), "the name box has the focus");
await prof.keyboard.type("Anna");
await shot("12-new-profile", prof);
await sheet.getByRole("button", { name: "Make it and open it" }).click();
await prof.waitForFunction(() => document.querySelector("#library .profile-open")?.textContent.includes("Anna"));
check(await prof.locator("#profiles").isHidden(), "making a profile opens it and closes the sheet");
check((await pieceButtons("Open")).length === 0, "a new profile has no pieces added");
// Add a piece in the new profile.
await prof.getByRole("button", { name: /^Preview Süssünk/ }).click();
await prof.waitForSelector("#score g.measure");
await prof.getByRole("button", { name: /^Add this piece/ }).click();
await prof.waitForSelector("#library", { state: "visible" });
await prof.waitForFunction(() => document.querySelector('#library-list .piece[aria-label^="Open Süssünk"]'));
check((await pieceButtons("Open")).length === 1, "a piece added in one profile is added there");
await shot("13-profile-pieces", prof);
// Back to the first: its pieces, without the one added for Anna.
await profileButton.click();
check((await sheet.locator(".profile").allTextContents()).map((t) => t.replace(/Open$/, "")).join() === "DDefault,AAnna", "the first profile comes first, then the others");
await sheet.getByRole("button", { name: /Default/ }).click();
await prof.waitForFunction(() => document.querySelector("#library .profile-open")?.textContent.includes("Default"));
check((await pieceButtons("Open")).join() === defaultAdded.join(), "the first profile keeps its own pieces");
check((await pieceButtons("Preview")).some((l) => l.startsWith("Preview Süssünk")), "and not the ones another profile added");
// No profile change during a take; one asked for while a correction is
// being saved waits for it, so the correction stays with its own take.
await openSegment(prof, "The Reaper", "Bars 5–8");
await prof.keyboard.press("Space");
await prof.waitForSelector(".count .beat");
check(!(await profileButton.isVisible()) && (await prof.locator("#profiles").isHidden()), "a take leaves no way to change profile");
await prof.waitForSelector(".verdict", { timeout: 15000 });
await prof.evaluate(() => (window.mockReviews = { delayMs: 1200, failNext: false, calls: [] }));
await prof.locator("#panel li:has(.finding-wrong_note) .dispute").click();
await prof.getByRole("button", { name: "‹ Pieces" }).click();
await profileButton.click();
await sheet.getByRole("button", { name: /Anna/ }).click();
check(await sheet.getByRole("button", { name: /Anna/ }).isDisabled(), "the profiles wait while a correction is saved");
await prof.waitForFunction(() => document.querySelector("#library .profile-open")?.textContent.includes("Anna"));
check(await prof.locator("#error").isHidden(), "the correction was saved before the profile changed");
await prof.evaluate(() => (window.mockReviews = undefined));
await profileButton.click();
await sheet.getByRole("button", { name: /Default/ }).click();
await prof.waitForFunction(() => document.querySelector("#library .profile-open")?.textContent.includes("Default"));
check(await prof.locator("#library .profile-open").evaluate((e) => e === document.activeElement), "after a change the profile button has the focus");
await openSegment(prof, "The Reaper", "Bars 5–8");
await prof.locator("#panel .take").first().click();
await prof.waitForSelector(".verdict");
check((await prof.locator("#panel li.disputed .finding-wrong_note").count()) === 1, "and it is kept with its take");
await prof.getByRole("button", { name: "‹ Pieces" }).click();
// Names are unique; the open profile can be renamed.
await profileButton.click();
await sheet.getByRole("button", { name: "+ New profile" }).click();
await prof.keyboard.type("anna");
await prof.keyboard.press("Enter");
await prof.waitForSelector("#profiles .notice[role=alert]");
check((await prof.locator("#profiles .notice[role=alert]").textContent()).includes("already a profile"), "a name already taken is refused");
await sheet.getByRole("button", { name: "Cancel" }).click();
check(await sheet.getByRole("button", { name: "+ New profile" }).evaluate((e) => e === document.activeElement), "Cancel gives the focus back to the button that opened the name box");
await sheet.getByRole("button", { name: "Rename Default" }).click();
await prof.locator("#profile-name-input").fill("Tim");
await prof.keyboard.press("Enter");
await prof.waitForFunction(() => document.querySelector("#library .profile-open")?.textContent.includes("Tim"));
check((await sheet.locator(".profile.open").textContent()).includes("Tim"), "renaming changes the name, not the pieces");
await shot("14-profiles", prof);
await prof.keyboard.press("Escape");
check(await prof.locator("#profiles").isHidden(), "Escape closes Profiles");
await prof.close();

// With more than one profile, the window opens by asking who is practising,
// with the one used last in focus; nothing is loaded until one is picked.
const opening = await browser.newPage({ viewport: { width: 1280, height: 800 }, deviceScaleFactor: shots ? 2 : 1 });
opening.on("pageerror", (e) => errors.push(String(e)));
opening.on("console", (m) => m.type() === "error" && errors.push(m.text()));
await opening.addInitScript(() => (window.mockProfiles = ["Anna", "Ben"]));
await opening.goto(url);
const splash = opening.locator("#splash");
await splash.locator(".profile").first().waitFor();
check((await splash.locator(".profile").allTextContents()).join() === "DDefaultLast time,AAnna,BBen", "the profiles are offered at start, the last one marked");
check(await splash.locator('.profile[data-profile="default"]').evaluate((e) => e === document.activeElement), "the one used last has the focus");
check(await opening.locator("#app").evaluate((e) => e.inert), "the window under it waits");
await shot("15-splash", opening);
await opening.keyboard.press("ArrowDown");
check(await splash.locator('.profile[data-profile="anna"]').evaluate((e) => e === document.activeElement), "the arrows move between the names");
await opening.keyboard.press("Enter");
await splash.waitFor({ state: "hidden" });
await opening.waitForFunction(() => document.querySelector("#auto .profile-open")?.textContent.includes("Anna"));
check(!(await opening.locator("#app").evaluate((e) => e.inert)), "picking a profile opens it");
await opening.locator("#auto").getByRole("radio", { name: "Free play" }).click();
await opening.waitForSelector("#library-list .piece");
check((await opening.locator("#library-list .piece").evaluateAll((ps) => ps.filter((p) => p.getAttribute("aria-label").startsWith("Open")).length)) === 0, "with that profile's pieces");
await opening.close();
// Picking the one already open just closes it.
const same = await browser.newPage({ viewport: { width: 1280, height: 800 } });
same.on("pageerror", (e) => errors.push(String(e)));
same.on("console", (m) => m.type() === "error" && errors.push(m.text()));
await same.addInitScript(() => (window.mockProfiles = ["Anna"]));
await same.goto(url);
await same.locator("#splash").getByRole("button", { name: /Default/ }).click();
await same.waitForFunction(() => document.querySelector("#auto .profile-open")?.textContent.includes("Default"));
check(await same.locator("#splash").isHidden(), "picking the profile already open goes straight in");
await same.close();

// A segment of more lines than the pane shows at once: The Reaper's bars
// 1–4 stretched to bars 1–16, four lines when engraved large. The score
// never scrolls during the take: the line being played and the next are
// shown, taking turns above and below.
const fixtures = JSON.parse(readFileSync(new URL("./fixtures.json", import.meta.url), "utf8"));
const long = fixtures.segments.find((s) => s.segment_id === 1);
const labels = fixtures.scores[long.title].score_bars.map((b) => b.label);
long.bars = labels.slice(0, 16).map((bar, measure) => ({ bar, measure, passes: [1] }));
long.cue.bars = labels.slice(0, 16).map((bar, measure) => ({ bar, beat_type: 8, beats: 6, measure, pass: 1, start: measure * 1.8 }));
long.cue.length = 16 * 1.8;
// Wait mode, on the window's piano: the notes waited for are lit on the
// score and the keys, a wrong key flashes red and changes nothing, each
// onset's keys move it on, and the last ends the take.
const wait = await browser.newPage({ viewport: { width: 1400, height: 900 }, deviceScaleFactor: shots ? 2 : 1 });
wait.on("pageerror", (e) => errors.push(String(e)));
await wait.addInitScript(() => localStorage.setItem("settings", JSON.stringify({ keyboard: true })));
await wait.goto(url);
await openSegment(wait, "The Reaper", "Bars 5–8");
await wait.getByText("Take options").click();
await wait.getByLabel("Wait mode").check();
check((await wait.locator("#options-summary").textContent()).includes("wait mode"), "wait mode shows in the take's options");
check((await wait.getByLabel("Cold attempt").isDisabled()) && !(await wait.getByLabel("Cold attempt").isChecked()) && (await wait.getByLabel("Metronome while playing").isDisabled()), "and it turns the cold attempt and the metronome off");
await wait.getByRole("button", { name: "Record" }).click();
await wait.waitForSelector("#score g.note.n-expected", { timeout: 15000 });
const expectedKeys = () => wait.$$eval("#keyboard .pkey.expected", (ks) => ks.map((k) => Number(k.dataset.pitch)));
const lit = () => wait.$$eval("#score g.note.n-expected", (ns) => ns.map((n) => n.id).sort().join());
const cursorAt = () => wait.$eval("#score .wait-cursor", (c) => Number(c.getAttribute("x")));
check((await wait.locator("#score .wait-cursor").count()) === 1, "a cursor marks the onset waited for");
const firstKeys = await expectedKeys();
check(firstKeys.length > 0 && firstKeys.length === (await wait.locator("#score g.note.n-expected").count()), `its notes are lit on the score and the piano (${firstKeys})`);
check((await wait.locator(".bar-of").textContent()).includes("wait · 1 of"), "the strip counts the onsets");
await shot("16-wait", wait);
// A wrong key: red, briefly, and still the same onset.
const before = await lit();
const wrong = Math.max(...firstKeys) + 1;
await wait.locator(`#keyboard .pkey[data-pitch="${wrong}"]`).click();
await wait.waitForSelector("#score g.note.n-wait-wrong");
check((await wait.locator(`#keyboard .pkey.wrong[data-pitch="${wrong}"]`).count()) === 1, "a wrong key flashes red on the piano");
await shot("17-wait-wrong", wait);
await wait.waitForFunction(() => !document.querySelector("#score .n-wait-wrong"));
check((await lit()) === before && (await wait.locator(".bar-of").textContent()).includes("wait · 1 of"), "and the score still waits for the same notes");
// Every onset's keys, one by one, to the end.
let onsets = 0;
let glided = 0;
let x = await cursorAt();
for (;;) {
  const keys = await expectedKeys();
  if (!keys.length) break;
  const id = await lit();
  for (const k of keys) await wait.locator(`#keyboard .pkey[data-pitch="${k}"]`).click();
  onsets++;
  if (!(await wait.locator("#score .wait-cursor").count())) break;
  await wait.waitForFunction((was) => [...document.querySelectorAll("#score g.note.n-expected")].map((n) => n.id).sort().join() !== was, id);
  const nx = await cursorAt();
  if (nx > x) glided++;
  x = nx;
  if (onsets === 4) await shot("18-wait-later", wait);
}
check(onsets > 10, `the take went through ${onsets} onsets`);
check(glided > onsets / 2, `the cursor moved on along the lines (${glided} of ${onsets})`);
await wait.waitForFunction(() => !document.querySelector(".recbar .rec-dot"), null, { timeout: 15000 });
check((await wait.locator("#score .wait-cursor, #score g.note.n-expected, #keyboard .pkey.expected").count()) === 0, "after the last onset the take ends and nothing is lit");
const asked = await wait.evaluate(() => window.lastTake);
check(asked.wait === true && asked.count_in === 0 && asked.metronome === false && asked.cold === false, `the take was asked for in wait mode (${JSON.stringify(asked)})`);
await wait.close();

const lines = await browser.newPage({ viewport: { width: 1400, height: 900 }, deviceScaleFactor: shots ? 2 : 1 });
lines.on("pageerror", (e) => errors.push(String(e)));
lines.on("console", (m) => m.type() === "error" && errors.push(m.text()));
await lines.route(/fixtures\.json/, (r) => r.fulfill({ contentType: "text/javascript", body: `export default ${JSON.stringify(fixtures)};` }));
await lines.goto(url);
await openSegment(lines, "The Reaper", "Bars 1–4");
await lines.locator("#panel .record").click();
await lines.waitForSelector("#score .now-bar", { timeout: 15000 });
// The lines in view, top to bottom, by their first bar, and whether the
// pane scrolls.
const inView = () =>
  lines.locator("#score").evaluate((s) => {
    const shown = [...s.querySelectorAll("g.system")].filter((g) => g.getBoundingClientRect().height > 0);
    shown.sort((a, b) => a.getBoundingClientRect().top - b.getBoundingClientRect().top);
    const first = shown.map((g) => g.querySelector("g.measure").getAttribute("data-n")).join(",");
    // Bars of the segment on the lines in view whose shading has no size.
    const unshaded = shown.flatMap((g) => [...g.querySelectorAll(".band")]).filter((r) => !(r.getBoundingClientRect().width > 0)).length;
    return { first, scrolls: s.scrollHeight > s.clientHeight || s.scrollTop > 0, unshaded, staves: shown.map((g) => Math.round(g.querySelector("g.staff").getBoundingClientRect().top)) };
  });
const atBar = (n) => lines.waitForFunction((b) => document.querySelector(".bar-label")?.textContent === `Bar ${b}`, String(n), { timeout: 30000 });
const start = await inView();
check(start.first === "1,5" && !start.scrolls, `a long segment starts on its first two lines, without scrolling (${JSON.stringify(start)})`);
await atBar(5);
await lines.waitForTimeout(400);
const second = await inView();
check(second.first === "10,5" && !second.scrolls, `on the second line, the third takes the first's place above it (${JSON.stringify(second)})`);
check(second.staves[1] === start.staves[1], `and the line being played has not moved (${JSON.stringify([start.staves, second.staves])})`);
await shot("15-two-lines", lines);
await atBar(10);
await lines.waitForTimeout(400);
const third = await inView();
check(third.first === "10,15" && !third.scrolls, `on the third line, the fourth goes below it (${JSON.stringify(third)})`);
await atBar(15);
await lines.waitForTimeout(400);
const last = await inView();
check(last.first === "10,15" && !last.scrolls && JSON.stringify(last.staves) === JSON.stringify(third.staves), `on the last line, the one before it stays above (${JSON.stringify(last)})`);
// The preview has no recorded take for this segment: the take ends with
// a message, and Record is back.
await lines.waitForSelector("#panel .record", { timeout: 15000 });
// A second take reuses the take's engraving, left on the last two lines:
// it starts on the first two again, every bar of the segment shaded.
await lines.locator("#panel .record").click();
await lines.waitForSelector("#score .now-bar", { timeout: 15000 });
const again = await inView();
check(again.first === "1,5" && !again.scrolls && again.unshaded === 0, `a second take starts on the first two lines, shaded (${JSON.stringify(again)})`);
await atBar(10);
await lines.waitForTimeout(400);
const later = await inView();
check(later.first === "10,15" && later.unshaded === 0, `and its later lines are shaded too (${JSON.stringify(later)})`);
await lines.locator("#panel .stop").click();
await lines.close();

// Auto schedule: the home screen, a short session with its escape hatches,
// a run-dry session with extras, and Free play's practice-status and
// archive controls.
{
  const auto = await browser.newPage({ viewport: { width: 1400, height: 900 }, deviceScaleFactor: shots ? 2 : 1 });
  auto.on("pageerror", (e) => errors.push(String(e)));
  auto.on("console", (m) => m.type() === "error" && errors.push(m.text()));
  await auto.goto(url);
  await auto.waitForSelector("#auto h2");
  const autoCard = (text) => auto.locator("#auto .auto-card", { hasText: text });
  check(await autoCard("Everything is paused").isVisible(), "with every piece paused, Auto schedule says so");
  check(await auto.getByRole("button", { name: "Start session" }).isDisabled(), "and has no session to start");
  check(!(await auto.locator("#auto").textContent()).match(/streak|overdue/i), "no streaks or overdue counts");
  await shot("20-auto-empty", auto);

  // Free play: a piece's status on its card and above its score; archive and
  // restore its bars.
  await auto.locator("#auto").getByRole("radio", { name: "Free play" }).click();
  await auto.waitForSelector("#library-list .piece");
  const reaperCard = auto.locator("#library-list .piece-card", { hasText: "The Reaper" });
  await reaperCard.getByRole("radio", { name: /: Active$/ }).click();
  await auto.waitForFunction(() => document.querySelector('#library-list .piece-card [aria-label$=": Active"][aria-checked="true"]'));
  check((await reaperCard.getByRole("radio", { name: /: Active$/ }).getAttribute("aria-checked")) === "true", "a piece card sets its practice status");
  await openSegment(auto, "The Reaper", "Bars 1–4");
  const headerStatus = auto.locator("#topbar .status-control");
  check((await headerStatus.getByRole("radio", { name: /: Active$/ }).getAttribute("aria-checked")) === "true", "the piece's header shows its status too");
  await shot("21-free-status", auto);
  const archive = auto.locator("#panel .segment-tools button").first();
  check((await archive.textContent()) === "Archive bars 1–4", "the open segment can be archived");
  await archive.click();
  check((await archive.textContent()) === "Archive? Tap again", "archiving asks first");
  await archive.click();
  await auto.waitForSelector("#panel .restore");
  check(!(await auto.locator("#topbar .tab", { hasText: "Bars 1–4" }).count()), "an archived segment's tab goes");
  await auto.getByRole("button", { name: "Restore bars 1–4" }).click();
  await auto.waitForFunction(() => document.querySelector("#topbar .seg-line")?.textContent.startsWith("Bars 1–4"));
  check(!(await auto.locator("#panel .restore").count()), "and comes back when restored");

  // Back to Auto schedule: the second piece made Active from its home.
  await auto.getByRole("button", { name: "‹ Pieces" }).click();
  await auto.locator("#library").getByRole("radio", { name: "Auto schedule" }).click();
  await auto.waitForSelector("#auto .health");
  await auto.locator("#auto .auto-pieces li", { hasText: "Five-finger" }).getByRole("radio", { name: /: Active$/ }).click();
  await auto.waitForFunction(() => document.querySelector("#auto .auto-pieces li:nth-child(2) [aria-checked='true']")?.textContent === "Active");
  check(await autoCard("Your repertoire").getByText("this week").isVisible(), "the home shows the week's minutes");
  check((await autoCard("Your repertoire").locator(".health-cell strong").allTextContents()).length === 4, "and the repertoire's health: learning, solid, needs refresh");
  await auto.getByRole("radiogroup", { name: "Time budget" }).getByRole("radio", { name: "10 min" }).click();
  await shot("22-auto-home", auto);
  await auto.getByRole("button", { name: "Start session" }).click();

  // 1. The opener: a cold review, metronome off.
  const stepCard = auto.locator("#panel .step-card");
  await stepCard.waitFor();
  await auto.waitForSelector("#score g.measure");
  check((await stepCard.textContent()).includes("Opener · Cold review"), `the session opens with a cold review and says why (${await stepCard.textContent()})`);
  check((await auto.locator("#session-clock").textContent()).match(/^(10:00|9:5\d) left$/) !== null, "the time left shows above the score");
  check(await auto.getByRole("progressbar", { name: "Session time used" }).isVisible(), "with how much is used");
  await shot("23-session-opener", auto);
  const playStep = async (button = "Record") => {
    await auto.locator("#panel").getByRole("button", { name: button, exact: true }).click();
    await auto.waitForSelector(".recbar .stop", { timeout: 15000 });
    await auto.waitForTimeout(600);
    await auto.locator(".recbar .stop").click();
    await auto.waitForSelector("#panel .verdict", { timeout: 15000 });
    return auto.evaluate(() => window.lastTake);
  };
  let stepTake = await playStep();
  check(stepTake.cold === true && stepTake.metronome === false && stepTake.wait === false, `the cold review is asked for cold, without the metronome (${JSON.stringify(stepTake)})`);
  check(await auto.getByRole("button", { name: "Continue ›" }).isVisible(), "its report shows, with Continue");
  await auto.waitForFunction(() => document.querySelector("#topbar .session-meta")?.textContent.includes("1 take"));
  check(
    (await auto.locator("#topbar .seg-line").textContent()).startsWith("Bars 1–4") && !(await auto.getByRole("button", { name: "Record again" }).count()),
    "above its report the bar still names the step played, and the take is counted",
  );
  await shot("24-session-report", auto);
  await auto.getByRole("button", { name: "Continue ›" }).click();

  // 2. Acquisition at both hands 60 %, wait mode suggested and on.
  await auto.waitForFunction(() => document.querySelector("#panel .step-card")?.textContent.includes("wait mode suggested"));
  const waitToggle = auto.getByLabel("Wait mode (suggested)");
  check(await waitToggle.isChecked(), "a suggested wait mode is switched on");
  check((await auto.locator("#topbar .seg-line").textContent()).includes("Both hands · 60%"), "at both hands, 60%");
  // The target tempo, inline: the plan follows.
  const target = Number(await auto.locator(".session-tempo strong").textContent());
  await auto.getByRole("button", { name: "Faster target" }).click();
  await auto.waitForFunction((t) => document.querySelector(".session-tempo strong")?.textContent === String(t + 2), target);
  check(
    (await auto.evaluate(() => window.sessionActions.some((a) => a.action === "tempo"))) && (await stepCard.textContent()).includes("Acquisition"),
    `a new target tempo re-plans, on the same segment (${target} → ${target + 2} bpm)`,
  );
  await shot("25-session-wait", auto);
  stepTake = await playStep();
  check(stepTake.wait === true && stepTake.cold === false && stepTake.count_in === 0, "the take is played in wait mode");
  await auto.getByRole("button", { name: "Continue ›" }).click();
  await auto.waitForFunction(() => !document.querySelector("#panel .step-card")?.textContent.includes("wait mode suggested") && document.querySelector("#panel .step-card")?.textContent.includes("Both 60%"));
  check(!(await auto.getByLabel("Wait mode").isChecked()) && (await auto.getByLabel("Metronome").isChecked()), "after a wait-mode pass: timed 60% again, with the metronome");
  // Step down, then skip for today.
  await auto.getByRole("button", { name: "‹ Step down" }).click();
  await auto.waitForFunction(() => document.querySelector("#panel .step-card")?.textContent.includes("(chosen)"));
  check((await auto.locator("#panel .ladder [aria-checked='true']").textContent()) === "LH 80%", "Step down picks the step below");
  await auto.getByRole("button", { name: "Next item · skip for today" }).click();

  // 3. A new segment: a cold probe, or straight onto the ladder.
  await auto.waitForFunction(() => document.querySelector("#panel .step-card")?.textContent.includes("New segment"));
  check(await auto.getByRole("button", { name: "Start on ladder" }).isVisible(), "a new segment offers its cold probe, and Start on ladder");
  await shot("26-session-probe", auto);
  await auto.getByRole("button", { name: "Start on ladder" }).click();
  await auto.waitForFunction(() => document.querySelector("#panel .ladder [aria-checked='true']")?.textContent === "RH 60%");
  check((await auto.locator("#topbar .seg-line").textContent()).includes("Right hand · 60%"), "Start on ladder goes to its bottom step");
  await auto.getByRole("button", { name: "Next item · skip for today" }).click();

  // 4. The closer: a play-through, or finish now.
  await auto.waitForFunction(() => document.querySelector("#panel .step-card")?.textContent.includes("To finish"));
  check(await auto.getByRole("button", { name: "Finish now" }).isVisible(), "the closer can be played or left");
  await shot("27-session-closer", auto);
  stepTake = await playStep("Play it");
  check(stepTake.cold === false && stepTake.metronome === false, "the play-through is a warm take, and its report shows");
  await auto.getByRole("button", { name: "Continue ›" }).click();
  await autoCard("That's the session").waitFor();
  check((await autoCard("That's the session").textContent()).includes("3 takes"), "the session ends after the closer");
  await auto.getByRole("button", { name: "Finish" }).click();
  await autoCard("How long do you have?").waitFor();
  check(await auto.getByText("2 items skipped for today.").isVisible(), "the skips last the day");

  // A second session that day: all caught up, with extras to pick.
  await auto.getByRole("button", { name: "Start session" }).click();
  await autoCard("All caught up for today").waitFor();
  const extras = await auto.locator("#auto .extra strong").allTextContents();
  check(extras.includes("A play-through") && !extras.includes("More warm practice"), `a session that runs dry offers extras, none skipped today (${extras})`);
  check(!(await auto.locator("#panel .step-card").isVisible()), "and starts none of them");
  await shot("28-run-dry", auto);
  await auto.locator("#auto .extra", { hasText: "A play-through" }).click();
  await stepCard.waitFor();
  check((await stepCard.textContent()).includes("Extra · Play-through"), "an extra starts when picked");
  const skipped = await auto.evaluate(() => window.sessionActions.filter((a) => a.action === "skip").length);
  check(skipped === 2, "two items were skipped");
  await auto.getByRole("button", { name: "End session" }).click();
  await autoCard("How long do you have?").waitFor();
  await auto.close();
}

check((await page.evaluate(() => window.emptyLists)) === 0, "the list of pieces never showed up empty");
check(errors.length === 0, `no errors in the page ${errors.join("; ")}`);
await browser.close();
