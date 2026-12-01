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
const shot = async (name) => shots && (await page.screenshot({ path: `${shots}/${name}.png` }));

// Log every sound the window starts: [time, frequency].
await page.addInitScript(() => {
  window.sounds = [];
  const start = OscillatorNode.prototype.start;
  OscillatorNode.prototype.start = function (...args) {
    window.sounds.push([performance.now(), this.frequency.value]);
    return start.apply(this, args);
  };
});
await page.goto(url);
await page.getByRole("button", { name: /Bars 5–8/ }).click();
await page.waitForSelector("#score g.measure");
check((await page.locator("#score .band").count()) === 4, "bars 5–8 are shaded");
check(await page.getByText("RH C5 · LH A3").isVisible(), "the cue names the first notes");
await shot("1-ready");

// Record: count-in, then the take ends by itself.
await page.keyboard.press("Space");
await page.waitForSelector(".count .beat.now");
await shot("2-count-in");
await page.waitForSelector(".count .play");
await page.waitForSelector("text=How did that go?", { timeout: 15000 });
check(!(await page.locator("#score g.note.n-wrong").count()), "no results are shown before the label");

// Label: Hard, a wrong note clicked on bar 6, a hesitation on bar 8.
await page.getByRole("radio", { name: /Hard/ }).click();
await page.getByRole("button", { name: "Wrong note" }).click();
const bar6 = page.locator("#score g.measure").nth(5);
const head = await bar6.locator("g.staff").first().locator("g.note").first().boundingBox();
await page.mouse.click(head.x + head.width / 2, head.y + head.height * 0.8);
check(await page.getByText("Wrong note, bar 6 beat 1").isVisible(), "a clicked note becomes a slip at its bar and beat");
await page.getByRole("button", { name: "Hesitation" }).click();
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
check(await page.getByText("You said Hard.").isVisible(), "the player's label is recalled");
await page.locator(".finding-hesitation").click();
await shot("4-report");

// A repeat: the error on the second pass is coloured and says which pass.
await page.getByRole("button", { name: "Whole piece" }).last().click();
await page.waitForSelector("#score .band");
await page.getByLabel("Cold attempt").uncheck();
await page.getByRole("button", { name: "Record" }).click();
await page.waitForSelector("text=How did that go?", { timeout: 15000 });
await page.getByRole("button", { name: "Skip" }).click();
await page.waitForSelector(".verdict");
const title = await page.locator("#score g.note.n-wrong title").textContent();
check(title === "pass 2: played G4 instead of F4", `the second-pass error names its pass (${title})`);
await shot("5-repeat");

// The computer keyboard: its keys are shown while recording and send notes.
await page.getByRole("button", { name: /Bars 5–8/ }).click();
await page.getByText("Piano and clicks").click();
await page.getByLabel("Computer keyboard instead of the piano").check();
check(await page.getByText("You will play on the computer keyboard").isVisible(), "the keyboard setting is visible before recording");
await page.evaluate(() => (window.sounds = []));
await page.getByRole("button", { name: "Record" }).click();
await page.waitForSelector(".card.keys");
await page.waitForSelector(".count .play");
const clicks = await page.evaluate(() => window.sounds.map((x) => x[1]));
check(clicks.length >= 4 && clicks.every((f) => f === 2000 || f === 1500), `the count-in clicks sound in the window (${clicks})`);
const before = await page.locator(".card.keys .label").textContent();
const pressed = await page.evaluate(() => performance.now());
await page.keyboard.down("z");
await page.keyboard.up("z");
const note = await page.evaluate(() => window.sounds[window.sounds.length - 1]);
check(note[0] >= pressed, "a key starts a sound in the window");
await page.keyboard.press("ArrowRight");
check((await page.locator(".card.keys .label").textContent()) !== before, `the arrows move the keys (${before})`);
await shot("6-keyboard");
const played = await page.evaluate(() => window.playedKeys);
check(Math.abs(note[1] - 440 * 2 ** ((played[0][1] - 69) / 12)) < 0.01, `the sound is the note played (${note[1].toFixed(1)} Hz)`);
check(played.length === 2 && played[0][0] === 0x90 && played[1][0] === 0x80 && played[0][1] === played[1][1], `a key sends a note on and off (${JSON.stringify(played)})`);
// The preview has no take left for these bars, so stopping ends in an error.
await page.getByRole("button", { name: "Stop" }).click();
await page.waitForSelector(".card.keys", { state: "detached" });
await page.keyboard.down("z");
check((await page.evaluate(() => window.playedKeys.length)) === 2, "keys play nothing once the take is over");

check(errors.length === 0, `no errors in the page ${errors.join("; ")}`);
await browser.close();
