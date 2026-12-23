// Recording with a microphone instead of MIDI: its settings, and what a
// take asks for and sounds like. Hearing itself is tested in Rust
// (crates/hearing, crates/practice).

import { calls, expect, openSegment, shot, test } from "./helpers";

test("a microphone instead of MIDI: chosen in Settings, then used by the takes", async ({ page }) => {
  await page.goto("/");
  await openSegment(page, "Repeat study");
  const settings = page.getByRole("button", { name: "Settings" });
  await settings.click();
  await expect(page.getByRole("radiogroup", { name: "MIDI input" }), "MIDI is what the app starts with").toBeVisible();
  await page.getByLabel(/Computer keyboard instead/).check();
  await page.getByLabel(/Microphone instead of MIDI/).check();
  await expect(page.getByLabel(/Computer keyboard instead/), "one or the other").not.toBeChecked();
  await expect(page.getByRole("radiogroup", { name: "MIDI input" })).toBeHidden();
  await expect(page.getByRole("radiogroup", { name: "Clicks to" }), "the clicks come from this computer").toBeHidden();
  await page.getByRole("radiogroup", { name: "Microphone" }).getByRole("radio", { name: "USB Microphone" }).click();
  await shot(page, "microphone-settings");
  await page.keyboard.press("Escape");

  await page.evaluate(() => (window.sounds = []));
  await page.getByRole("button", { name: "Record" }).click();
  await page.waitForSelector(".bar-now");
  const [req] = (await calls(page, "startTake")).at(-1)!;
  expect(req).toMatchObject({ keyboard: false, microphone: true, microphone_name: "USB Microphone" });
  const clicks = await page.evaluate(() => window.sounds.map((x) => x[1]));
  expect(clicks.length, "the count-in sounds in the window").toBeGreaterThanOrEqual(3);
  expect(clicks.every((f) => f === 8000 || f === 6500), `too high to be taken for notes (${clicks})`).toBe(true);
  await page.getByRole("button", { name: "Stop" }).click();

  // It is kept, and another way in turns it off.
  await page.reload();
  await settings.click();
  await expect(page.getByLabel(/Microphone instead of MIDI/)).toBeChecked();
  await page.getByLabel(/Computer keyboard instead/).check();
  await expect(page.getByLabel(/Microphone instead of MIDI/)).not.toBeChecked();
});
