// Takes beyond the plain one: wait mode on the window's piano, and a
// segment of more lines than the pane shows at once.

import { readFileSync } from "node:fs";
import { expect, lastTake, openSegment, shot, test } from "./helpers";

test("wait mode on the window's piano", async ({ page }) => {
  // The notes waited for are lit on the score and the keys, a wrong key
  // flashes red and changes nothing, each onset's keys move it on, and the
  // last ends the take.
  await page.addInitScript(() => localStorage.setItem("settings", JSON.stringify({ keyboard: true })));
  await page.goto("/");
  await openSegment(page, "Minuet in G", "Bars 5–8");
  await page.getByText("Take options").click();
  await page.getByLabel("Wait mode").check();
  await expect(page.locator("#options-summary"), "wait mode shows in the take's options").toContainText("wait mode");
  await expect(page.getByLabel("Cold attempt"), "it turns the cold attempt off").toBeDisabled();
  await expect(page.getByLabel("Cold attempt")).not.toBeChecked();
  await expect(page.getByLabel("Metronome while playing"), "and the metronome").toBeDisabled();
  await page.getByRole("button", { name: "Record" }).click();
  await page.waitForSelector("#score g.note.n-expected");
  const expectedKeys = () => page.$$eval("#keyboard .pkey.expected", (ks) => ks.map((k) => Number((k as HTMLElement).dataset.pitch)));
  const lit = () => page.$$eval("#score g.note.n-expected", (ns) => ns.map((n) => n.id).sort().join());
  const cursorAt = () => page.$eval("#score .wait-cursor", (c) => Number(c.getAttribute("x")));
  await expect(page.locator("#score .wait-cursor"), "a cursor marks the onset waited for").toHaveCount(1);
  const firstKeys = await expectedKeys();
  expect(firstKeys.length, "its notes are lit on the piano").toBeGreaterThan(0);
  await expect(page.locator("#score g.note.n-expected"), "and on the score").toHaveCount(firstKeys.length);
  await expect(page.locator(".bar-of"), "the strip counts the onsets").toContainText("wait · 1 of");
  await shot(page, "16-wait");

  // A wrong key: red, briefly, and still the same onset.
  const before = await lit();
  const wrong = Math.max(...firstKeys) + 1;
  await page.locator(`#keyboard .pkey[data-pitch="${wrong}"]`).click();
  await page.waitForSelector("#score g.note.n-wait-wrong");
  await expect(page.locator(`#keyboard .pkey.wrong[data-pitch="${wrong}"]`), "a wrong key flashes red on the piano").toHaveCount(1);
  await shot(page, "17-wait-wrong");
  await expect(page.locator("#score .n-wait-wrong")).toHaveCount(0);
  expect(await lit(), "and the score still waits for the same notes").toBe(before);
  await expect(page.locator(".bar-of")).toContainText("wait · 1 of");

  // Every onset's keys, one by one, to the end.
  let onsets = 0;
  let glided = 0;
  let x = await cursorAt();
  for (;;) {
    const keys = await expectedKeys();
    if (!keys.length) break;
    const id = await lit();
    for (const k of keys) await page.locator(`#keyboard .pkey[data-pitch="${k}"]`).click();
    onsets++;
    if (!(await page.locator("#score .wait-cursor").count())) break;
    await page.waitForFunction((was) => [...document.querySelectorAll("#score g.note.n-expected")].map((n) => n.id).sort().join() !== was, id);
    const nx = await cursorAt();
    if (nx > x) glided++;
    x = nx;
    if (onsets === 4) await shot(page, "18-wait-later");
  }
  expect(onsets, "the take goes through every onset").toBeGreaterThan(10);
  expect(glided, `the cursor moves on along the lines (${glided} of ${onsets})`).toBeGreaterThan(onsets / 2);
  await expect(page.locator(".recbar .rec-dot")).toHaveCount(0);
  await expect(page.locator("#score .wait-cursor, #score g.note.n-expected, #keyboard .pkey.expected"), "after the last onset the take ends and nothing is lit").toHaveCount(0);
  expect(await lastTake(page), "the take was asked for in wait mode").toMatchObject({ wait: true, count_in: 0, metronome: false, cold: false });
});

test("a long segment: the line played and the next, never scrolled", async ({ page }) => {
  // Minuet in G's bars 1–4 stretched to bars 1–20, four lines when engraved
  // large. The score never scrolls during the take: the line being played
  // and the next are shown, taking turns above and below.
  const fixtures = JSON.parse(readFileSync(new URL("../test/fixtures.json", import.meta.url), "utf8"));
  const long = fixtures.segments.find((s: { segment_id: number }) => s.segment_id === 1);
  const labels: string[] = fixtures.scores[long.title].score_bars.map((b: { label: string }) => b.label);
  long.bars = labels.slice(0, 20).map((bar, measure) => ({ bar, measure, passes: [1] }));
  long.cue.bars = labels.slice(0, 20).map((bar, measure) => ({ bar, beat_type: 4, beats: 3, measure, pass: 1, start: measure * 1.4 }));
  long.cue.length = 20 * 1.4;
  await page.route(/fixtures\.json/, (r) => r.fulfill({ contentType: "text/javascript", body: `export default ${JSON.stringify(fixtures)};` }));
  await page.goto("/");
  await openSegment(page, "Minuet in G", "Bars 1–4");
  await page.locator("#panel .record").click();
  await page.waitForSelector("#score .now-bar");
  // The lines in view, top to bottom, by their first bar, and whether the
  // pane scrolls.
  const inView = () =>
    page.locator("#score").evaluate((s) => {
      const shown = [...s.querySelectorAll("g.system")].filter((g) => g.getBoundingClientRect().height > 0);
      shown.sort((a, b) => a.getBoundingClientRect().top - b.getBoundingClientRect().top);
      const first = shown.map((g) => g.querySelector("g.measure")!.getAttribute("data-n")).join(",");
      // Bars of the segment on the lines in view whose shading has no size.
      const unshaded = shown.flatMap((g) => [...g.querySelectorAll(".band")]).filter((r) => !(r.getBoundingClientRect().width > 0)).length;
      return { first, scrolls: s.scrollHeight > s.clientHeight || s.scrollTop > 0, unshaded, staves: shown.map((g) => Math.round(g.querySelector("g.staff")!.getBoundingClientRect().top)) };
    });
  const atBar = (n: number) => expect(page.locator(".bar-label")).toHaveText(`Bar ${n}`, { timeout: 30_000 });
  /** Once the lines have moved for the bar played, how they show. */
  const linesAt = async (first: string) => {
    await expect.poll(async () => (await inView()).first).toBe(first);
    return inView();
  };
  const start = await inView();
  expect(start, "a long segment starts on its first two lines, without scrolling").toMatchObject({ first: "1,6", scrolls: false });
  await atBar(6);
  const second = await linesAt("12,6");
  expect(second.scrolls, "on the second line, the third takes the first's place above it, without scrolling").toBe(false);
  expect(second.staves[1], "and the line being played has not moved").toBe(start.staves[1]);
  await shot(page, "15-two-lines");
  await atBar(12);
  const third = await linesAt("12,18");
  expect(third.scrolls, "on the third line, the fourth goes below it").toBe(false);
  await atBar(18);
  // The lines stay as they are: give them the time they took to move before.
  await page.waitForTimeout(400);
  const last = await inView();
  expect(last, "on the last line, the one before it stays above").toEqual({ ...third, unshaded: last.unshaded });
  // The preview has no recorded take for this segment: the take ends with
  // a message, and Record is back.
  await page.waitForSelector("#panel .record");
  // A second take reuses the take's engraving, left on the last two lines:
  // it starts on the first two again, every bar of the segment shaded.
  await page.locator("#panel .record").click();
  await page.waitForSelector("#score .now-bar");
  expect(await inView(), "a second take starts on the first two lines, shaded").toMatchObject({ first: "1,6", scrolls: false, unshaded: 0 });
  await atBar(12);
  const later = await linesAt("12,18");
  expect(later.unshaded, "and its later lines are shaded too").toBe(0);
  await page.locator("#panel .stop").click();
});
