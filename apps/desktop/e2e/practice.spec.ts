// The practice screen: a take's options, a repeat, the computer keyboard,
// and the hand and tempo variants.

import { calls, expect, lastTake, openSegment, shot, test } from "./helpers";

test("a repeat: the take's options, and an error on the second pass", async ({ page }) => {
  await page.goto("/");
  await openSegment(page, "Repeat study");
  await page.waitForSelector("#score .band");
  await expect(page.getByLabel("Cold attempt"), "the take's options are folded away").toBeHidden();
  await page.getByText("Take options").click();
  // The options show their own state: the panel is not drawn anew under them.
  await page.locator("#panel .options").evaluate((d) => ((d as HTMLElement).dataset.kept = "1"));
  await page.getByLabel("Cold attempt").uncheck();
  await expect(page.locator("#options-summary"), "the folded options say what they are").toContainText("practice");
  // The tempo has no field to type in: − and + step it, and it can go back.
  const tempo = page.getByRole("group", { name: "Tempo" });
  const shown = async () => Number(await tempo.locator("strong").textContent());
  const target = await shown();
  await expect(page.getByRole("button", { name: `Back to ${target}` }), "at the target tempo there is nothing to reset").toBeHidden();
  await tempo.getByRole("button", { name: "Faster" }).click();
  await tempo.getByRole("button", { name: "Faster" }).click();
  await tempo.getByRole("button", { name: "Slower" }).click();
  expect(await shown(), "the tempo steps by 2").toBe(target + 2);
  await expect(page.locator("#options-summary"), "and the summary follows it").toHaveText(new RegExp(`^${target + 2} bpm \\(target ${target}\\)`));
  await page.getByRole("button", { name: `Back to ${target}` }).click();
  expect(await shown(), "and goes back to the target").toBe(target);
  await tempo.getByRole("button", { name: "Faster" }).click({ delay: 1000 });
  expect(await shown(), "holding + keeps stepping").toBeGreaterThanOrEqual(target + 6);
  await page.getByRole("button", { name: `Back to ${target}` }).click();
  await tempo.getByRole("button", { name: "Faster" }).click();
  // The count-in is a row of buttons.
  const countIn = page.getByRole("radiogroup", { name: "Count-in" });
  await countIn.getByRole("radio", { name: "Two bars" }).click();
  await expect(countIn.getByRole("radio", { name: "Two bars" }), "the count-in is chosen with a button").toHaveAttribute("aria-checked", "true");
  await expect(page.locator('#panel .options[data-kept="1"]'), "and the options change in place").toHaveCount(1);
  await countIn.getByRole("radio", { name: "One bar" }).click();
  await page.getByRole("button", { name: "Record" }).click();
  expect((await lastTake(page)).tempo, "the take is recorded at the stepped tempo").toBe(target + 2);
  // The whole piece would take a minute: stop it once it is under way.
  await page.waitForSelector(".bar-now");
  await page.getByRole("button", { name: "Stop" }).click();
  await page.waitForSelector(".verdict");
  await expect(page.locator("#score g.note.n-wrong title"), "the second-pass error names its pass").toHaveText("pass 2: played G4 instead of F4");
  await shot(page, "5-repeat");
});

test("the computer keyboard: a piano that sounds at any time, recorded only during a take", async ({ page }) => {
  const lastSound = () => page.evaluate(() => window.sounds[window.sounds.length - 1]?.[1]);
  const hz = (p: number) => 440 * 2 ** ((p - 69) / 12);
  const playedKeys = async () => (await calls(page, "playKey")).map((args) => args[0] as number[]);
  await page.goto("/");
  await openSegment(page, "The Reaper", "Bars 5–8");
  await expect(page.getByRole("radiogroup", { name: "MIDI input" }), "the piano's settings are out of the way").toHaveCount(0);
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.locator("#keyboard"), "no piano at the bottom before keyboard mode").toBeHidden();
  await expect(page.getByRole("radiogroup", { name: "MIDI input" }).getByRole("radio", { name: "Digital Piano MIDI 1" }), "the MIDI ports are buttons in Settings").toBeVisible();
  await page.getByLabel("Computer keyboard instead of the piano").check();
  await expect(page.locator("#keyboard"), "keyboard mode shows a piano at the bottom").toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.locator("#settings"), "Escape closes Settings").toBeHidden();
  await expect(page.locator("#keyboard .pkey"), "it has 88 keys").toHaveCount(88);
  await expect(page.locator("#keyboard .pkey.reach"), "29 of them are on the computer keyboard").toHaveCount(29);
  const range = await page.locator("#keyboard-range").textContent();
  const zKey = page.locator("#keyboard .pkey.reach").first();
  const zPitch = Number(await zKey.getAttribute("data-pitch"));
  await expect(zKey, "the lowest one is labelled with its letter").toHaveText(/^Z/);
  await page.locator("body").click({ position: { x: 600, y: 400 } });
  await page.evaluate(() => (window.sounds = []));
  await page.keyboard.down("z");
  await expect(zKey, "a pressed key lights up").toHaveClass(/\bdown\b/);
  expect(Math.abs((await lastSound()) - hz(zPitch)), "and sounds outside a take").toBeLessThan(0.01);
  await page.keyboard.up("z");
  await expect(zKey, "and goes dark on release").not.toHaveClass(/\bdown\b/);
  await page.keyboard.press("ArrowRight");
  await expect(page.locator("#keyboard-range"), "the arrows move the letters").not.toHaveText(range!);
  await page.keyboard.press("ArrowLeft");
  await page.getByRole("button", { name: "Letters an octave higher" }).click();
  await expect(page.locator("#keyboard-range"), "so do the buttons above the keys").not.toHaveText(range!);
  await page.getByRole("button", { name: "Letters an octave lower" }).click();
  await expect(page.locator("#keyboard-range"), "both ways").toHaveText(range!);
  await page.locator('#keyboard .pkey[data-pitch="69"]').click();
  expect(Math.abs((await lastSound()) - 440), "the mouse plays a key").toBeLessThan(0.01);
  expect(await playedKeys(), "nothing is recorded outside a take").toEqual([]);

  await expect(page.getByText("You will play on the computer keyboard"), "the keyboard setting is visible before recording").toBeVisible();
  await page.evaluate(() => (window.sounds = []));
  await page.getByRole("button", { name: "Record" }).click();
  await page.waitForSelector(".bar-now");
  const clicks = await page.evaluate(() => window.sounds.map((x) => x[1]));
  expect(clicks.length, "the count-in clicks sound in the window").toBeGreaterThanOrEqual(4);
  expect(clicks.every((f) => f === 2000 || f === 1500), `only clicks sound (${clicks})`).toBe(true);
  await expect(page.locator("#keyboard-range"), "the piano says it is recording").toContainText("recording");
  await page.keyboard.down("z");
  await page.keyboard.up("z");
  await shot(page, "6-keyboard");
  expect((await playedKeys()).map((b) => b.slice(0, 2)), "during a take a key is recorded on and off").toEqual([
    [0x90, zPitch],
    [0x80, zPitch],
  ]);
  expect(Math.abs((await lastSound()) - hz(zPitch)), "and heard").toBeLessThan(0.01);
  await page.getByRole("button", { name: "Stop" }).click();
  await expect(page.locator("#keyboard-range")).not.toContainText("recording");
  await page.keyboard.down("z");
  await page.keyboard.up("z");
  expect(await playedKeys(), "after the take keys are heard but not recorded").toHaveLength(2);
});

test("hand and tempo variants: two rows of buttons", async ({ page }) => {
  await page.goto("/");
  await openSegment(page, "The Reaper", "Bars 5–8");
  const handsRow = page.getByRole("radiogroup", { name: "Hands" });
  const speedRow = page.getByRole("radiogroup", { name: "Speed" });
  await expect(handsRow.getByRole("radio"), "bars 5–8 come in three hands").toHaveCount(3);
  await expect(speedRow.getByRole("radio"), "by three speeds").toHaveCount(3);
  await expect(page.locator("#score g.other-hand"), "both hands: no notes are greyed").toHaveCount(0);
  // The right hand at 60% greys the left hand's notes and names itself in
  // the heading.
  await handsRow.getByRole("radio", { name: "Right hand" }).click();
  await expect(page.locator(".seg-line")).toContainText("Right hand");
  await speedRow.getByRole("radio", { name: "60%" }).click();
  await expect(page.locator(".seg-line")).toContainText("60%");
  await page.waitForSelector("#score g.note.other-hand");
  await expect(page.locator(".seg-line"), "the heading names the variant").toContainText("Right hand · 60% tempo · 6/8 · target 60 bpm");
  await expect(page.getByText("RH D4 B4", { exact: true }), "the cue names the right hand's first notes only").toBeVisible();
  const staves = await page
    .locator("#score g.measure")
    .nth(5)
    .evaluate((m) => [...m.querySelectorAll("g.staff")].map((s) => [s.querySelectorAll("g.note").length, s.querySelectorAll("g.note.other-hand").length]));
  expect(staves[0][1], "the right hand's notes are not greyed").toBe(0);
  expect(staves[1][0], "the left hand has notes").toBeGreaterThan(0);
  expect(staves[1][1], "all greyed").toBe(staves[1][0]);
  await expect(handsRow.getByRole("radio", { name: "Right hand" }), "the rows mark the open variant").toHaveAttribute("aria-checked", "true");
  await expect(speedRow.getByRole("radio", { name: "60%" })).toHaveAttribute("aria-checked", "true");
  await page.locator("#topbar .tab", { hasText: "Bars 1–4" }).click();
  await expect(page.locator(".seg-line")).toHaveText(/^Bars 1–4/);
  await expect(page.locator(".seg-line"), "another segment's tab keeps the hands and speed").toContainText("Right hand · 60% tempo");
  await shot(page, "7-variant");
});
