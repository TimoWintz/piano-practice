// End-to-end check of the window in a browser, against the mock backend:
// `npm run dev` in one terminal, then `node test/e2e.mjs [screenshot-dir]`.
// It records a take, labels it by clicking the score, and checks the report
// colours the right notes.

import { mkdirSync } from "node:fs";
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
await page.addInitScript(logSounds);
await page.goto(url);
await page.getByRole("button", { name: /Bars 5–8/ }).click();
await page.waitForSelector("#score g.measure");
check((await page.locator("#score .band").count()) === 4, "bars 5–8 are shaded");
check(await page.getByText("RH D4 B4 · LH G3").isVisible(), "the cue names the first notes");
await shot("1-ready");

// Record: count-in, then the take ends by itself.
await page.keyboard.press("Space");
await page.waitForSelector(".count .beat.now");
await shot("2-count-in");
// The bar being played is marked on the score and named in the panel.
const nowBar = () => page.locator("#score .now-bar").evaluate((r) => r.closest("g.measure").getAttribute("data-n"));
await page.waitForSelector("#score .now-bar");
check((await nowBar()) === "5" && (await page.locator(".bar-label").textContent()) === "Bar 5", "bar 5 is marked when the segment starts");
await shot("2b-bar-5");
await page.waitForFunction(() => document.querySelector(".bar-label")?.textContent === "Bar 6");
check((await nowBar()) === "6" && (await page.locator("#score .now-bar").count()) === 1, "the mark moves on to bar 6");
// Nobody presses Stop: the take ends after bar 8.
await page.waitForSelector("text=How did that go?", { timeout: 15000 });
check(!(await page.locator("#score .now-bar").count()), "the mark is gone once the take ends");
check(!(await page.locator("#score g.note.n-wrong").count()), "no results are shown before the label");

// Label: Hard, a wrong note clicked on bar 6, a hesitation on bar 8.
await page.getByRole("radio", { name: /Hard/ }).click();
await page.getByRole("radio", { name: "Wrong note", exact: true }).click();
const bar6 = page.locator("#score g.measure").nth(5);
const head = await bar6.locator("g.staff").first().locator("g.note").first().boundingBox();
await page.mouse.click(head.x + head.width / 2, head.y + head.height * 0.8);
check(await page.getByText("Wrong note, bar 6 beat 1").isVisible(), "a clicked note becomes a slip at its bar and beat");
// The other hand on the same beat is a second slip.
const lhHead = await bar6.locator("g.staff").nth(1).locator("g.note").first().boundingBox();
await page.mouse.click(lhHead.x + lhHead.width / 2, lhHead.y + lhHead.height * 0.8);
check((await page.locator("ul.slips li", { hasText: "Wrong note, bar 6 beat 1" }).count()) === 2, "a second note on the same beat is a second slip");
await page.mouse.click(lhHead.x + lhHead.width / 2, lhHead.y + lhHead.height * 0.8);
check((await page.locator("ul.slips li").count()) === 2, "the same note twice is one slip");
await page.getByRole("radio", { name: "Hesitation", exact: true }).click();
const bar8 = page.locator("#score g.measure").nth(7);
const box = await bar8.boundingBox();
await page.mouse.click(box.x + box.width * 0.5, box.y + box.height * 0.9);
check(await page.getByText(/Hesitation, bar 8/).isVisible(), "a click in a bar places a slip there");
const bar12 = await page.locator("#score g.measure").nth(11).boundingBox();
await page.mouse.click(bar12.x + bar12.width / 2, bar12.y + bar12.height / 2);
check(await page.getByText("Bar 12 is not part of this segment.").isVisible(), "bars outside the segment are refused");
await shot("3-label");
await page.getByRole("button", { name: "Save and see the report" }).click();

// Report.
await page.waitForSelector(".verdict");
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
check(await page.getByText("You said Hard.").isVisible(), "the player's label is recalled");
await page.locator(".finding-hesitation").click();
await shot("4-report");

// A repeat: the error on the second pass is coloured and says which pass.
await page.getByRole("button", { name: "Whole piece" }).last().click();
await page.waitForSelector("#score .band");
await page.getByLabel("Cold attempt").uncheck();
// The tempo has no field to type in: − and + step it, and it can go back.
const tempo = page.getByRole("group", { name: "Tempo" });
const target = Number(await tempo.locator("strong").textContent());
check(!(await page.getByRole("button", { name: `Back to ${target}` }).isVisible()), "at the target tempo there is nothing to reset");
await tempo.getByRole("button", { name: "Faster" }).click();
await tempo.getByRole("button", { name: "Faster" }).click();
await tempo.getByRole("button", { name: "Slower" }).click();
check(Number(await tempo.locator("strong").textContent()) === target + 2, `the tempo steps by 2 (${target} → ${target + 2})`);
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
await countIn.getByRole("radio", { name: "One bar" }).click();
await page.getByRole("button", { name: "Record" }).click();
check((await page.evaluate(() => window.lastTake)).tempo === target + 2, "the take is recorded at the stepped tempo");
// The whole piece would take a minute: stop it once it is under way.
await page.waitForSelector(".bar-now");
await page.getByRole("button", { name: "Stop" }).click();
await page.waitForSelector("text=How did that go?", { timeout: 15000 });
await page.getByRole("button", { name: "Skip" }).click();
await page.waitForSelector(".verdict");
const title = await page.locator("#score g.note.n-wrong title").textContent();
check(title === "pass 2: played G4 instead of F4", `the second-pass error names its pass (${title})`);
await shot("5-repeat");

// The computer keyboard: a piano at the bottom that sounds at any time, and
// whose notes are recorded only during a take.
const lastSound = () => page.evaluate(() => window.sounds[window.sounds.length - 1]?.[1]);
const hz = (p) => 440 * 2 ** ((p - 69) / 12);
await page.getByRole("button", { name: /Bars 5–8/ }).click();
await page.getByText("Piano and clicks").click();
check(!(await page.locator("#keyboard").isVisible()), "no piano at the bottom before keyboard mode");
check(await page.getByRole("radiogroup", { name: "MIDI input" }).getByRole("radio", { name: "Digital Piano MIDI 1" }).isVisible(), "the MIDI ports are buttons");
await page.getByLabel("Computer keyboard instead of the piano").check();
check(await page.locator("#keyboard").isVisible(), "keyboard mode shows a piano at the bottom");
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

// Hand and tempo variants: the open segment shows a grid; the right hand at
// 60% greys the left hand's notes and names itself in the heading.
const grid = page.getByRole("group", { name: "Hands and tempo for bars 5–8" });
check((await grid.getByRole("button").count()) === 9, "bars 5–8 come in nine hand and tempo variants");
check((await page.locator("#score g.other-hand").count()) === 0, "both hands: no notes are greyed");
await grid.getByRole("button", { name: /^Right hand at 60%/ }).click();
await page.waitForSelector("#score g.note.other-hand");
const heading = await page.locator(".seg-line").textContent();
check(heading.includes("Right hand · 60% tempo · 6/8 · target 60 quarter notes"), `the heading names the variant (${heading})`);
check(await page.getByText("RH D4 B4", { exact: true }).isVisible(), "the cue names the right hand's first notes only");
const staves = await page.locator("#score g.measure").nth(5).evaluate((m) =>
  [...m.querySelectorAll("g.staff")].map((s) => [s.querySelectorAll("g.note").length, s.querySelectorAll("g.note.other-hand").length]),
);
check(staves[0][1] === 0 && staves[1][0] > 0 && staves[1][1] === staves[1][0], `the left hand's notes are greyed, the right's are not (${JSON.stringify(staves)})`);
check((await grid.getByRole("button", { name: /^Right hand at 60%/ }).getAttribute("aria-current")) === "true", "the grid marks the open variant");
await shot("7-variant");

// Finding a piece: search, a tag, a level; the choice survives a reload.
const titles = () => page.locator("#library-list .piece-title").allTextContents();
const search = page.getByRole("searchbox", { name: "Search pieces" });
await search.fill("BARTOK");
check((await titles()).join() === "Süssünk, süssünk valamit, For Children book 1 no. 1", "the search ignores case and accents");
check((await page.locator("#library-count").textContent()).startsWith("1 of"), "the list says how many pieces match");
await page.getByRole("button", { name: "Clear the search" }).click();
check((await search.inputValue()) === "" && (await titles()).length > 3, "a button clears the search");
check(!(await page.getByRole("button", { name: "Clear the search" }).isVisible()), "and hides with nothing to clear");
await page.locator("#library-tags .tag-toggle", { hasText: "chords" }).click();
await page.getByRole("button", { name: "Level 2", exact: true }).click();
check((await titles()).join() === "Melody, Album for the Young op. 68 no. 1", "a tag and a level narrow the list");
await shot("8-filter");
await page.reload();
await page.waitForSelector("#library-list .piece");
check((await titles()).length === 1 && (await page.getByRole("button", { name: "Level 2", exact: true }).getAttribute("aria-pressed")) === "true", "the filter is kept");
await page.getByRole("button", { name: "Show all" }).click();
check((await titles()).length > 3, "Show all clears it");
await page.getByRole("radiogroup", { name: "Order" }).getByRole("radio", { name: "Title" }).click();
check((await titles())[0].startsWith("Melody"), "the pieces sort by title");

// Previewing a piece before adding it: its score, its segments, then add.
const bartok = page.locator("#library-list .piece", { hasText: "Süssünk" });
await bartok.getByRole("button", { name: /^Preview Süssünk/ }).click();
await page.waitForFunction(() => document.querySelectorAll("#score g.measure").length === 24);
check((await page.locator("#heading h2").textContent()).startsWith("Süssünk"), "the preview shows the piece's score");
check((await page.locator("#heading").textContent()).includes("Preview · Béla Bartók · level 2 · 2/4"), "the heading says it is a preview");
check(!(await page.locator("#score .band").count()), "nothing is shaded at first");
check(!(await page.locator("#panel .record").count()), "a preview cannot be recorded");
await page.locator("#panel").getByRole("button", { name: /Bars 5–8/ }).click();
await page.waitForFunction(() => document.querySelectorAll("#score .band").length === 4);
const shaded = await page.locator("#score .band").evaluateAll((rs) => rs.map((r) => r.closest("g.measure").getAttribute("data-n")));
check(shaded.join() === "5,6,7,8", `a segment of the preview is shaded (${shaded})`);
check(await page.getByRole("button", { name: "Add this piece and open bars 5–8" }).isVisible(), "the add button says where it goes next");
await shot("9-preview");
await page.getByRole("button", { name: "Add this piece and open bars 5–8" }).click();
await page.waitForFunction(() => !document.querySelector("#heading h2"));
check(!(await bartok.getByRole("button", { name: /^Preview/ }).count()), "an added piece has no preview button");
// From a preview to a segment: the heading and sidebar follow.
await page.locator("#library-list .piece", { hasText: "Melody" }).getByRole("button", { name: /^Preview Melody/ }).click();
await page.waitForFunction(() => document.querySelector("#heading")?.textContent.includes("Preview · Robert Schumann"));
await page.locator("#library-list .piece", { hasText: "Reaper" }).getByRole("button", { name: /Bars 1–4/ }).click();
await page.waitForFunction(() => document.querySelector("#heading h2")?.textContent.startsWith("The Reaper's Song"));
check(!(await page.locator("#heading").textContent()).includes("Preview"), "opening a segment leaves the preview's heading");
check(!(await page.locator("#library-list .piece.previewing").count()), "and its mark in the sidebar");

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
await tap(touch.getByRole("button", { name: /Bars 5–8/ }));
await touch.waitForSelector("#score g.measure");
const tTempo = touch.getByRole("group", { name: "Tempo" });
const tTarget = Number(await tTempo.locator("strong").textContent());
await tap(tTempo.getByRole("button", { name: "Faster" }));
check(Number(await tTempo.locator("strong").textContent()) === tTarget + 2, "a tap on + steps the tempo once");
await tap(touch.getByRole("button", { name: `Back to ${tTarget}` }));
await tap(touch.getByRole("button", { name: "Record" }));
await touch.waitForSelector("text=How did that go?", { timeout: 15000 });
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
await tap(touch.getByRole("button", { name: "Skip" }));
await touch.waitForSelector(".verdict");
await tap(touch.getByRole("button", { name: "Done" }));
await tap(touch.getByText("Piano and clicks"));
await tap(touch.getByText("Computer keyboard instead of the piano"));
check(await touch.locator("#keyboard").isVisible(), "a tap on the switch's label turns keyboard mode on");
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
// and Piano and clicks still shows its disclosure triangle.
check((await touch.locator('#keyboard .pkey[data-pitch="60"] .octave').evaluate((e) => getComputedStyle(e).fontSize)) === "12px", "the keys' C labels stay small");
check((await touch.locator(".settings summary").evaluate((e) => getComputedStyle(e).display)) === "list-item", "the settings summary keeps its triangle");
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

check(errors.length === 0, `no errors in the page ${errors.join("; ")}`);
await browser.close();
