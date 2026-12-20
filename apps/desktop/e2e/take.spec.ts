// A take of The Reaper's bars 5–8: recording it, the report colouring the
// right notes, and correcting the report (the grade, a finding, and a slip
// placed by clicking the score).

import { calls, expect, failNext, openSegment, shot, slow, test } from "./helpers";

test("a take, its report and the player's grade", async ({ page }) => {
  await page.goto("/");
  await page.waitForSelector("#auto h2");
  expect((await page.locator("#auto").isVisible()) && !(await page.locator("#score").isVisible()), "the window opens on Auto schedule, without a score").toBe(true);
  await openSegment(page, "The Reaper", "Bars 5–8");
  await expect(page.locator("#score .band"), "bars 5–8 are shaded").toHaveCount(4);
  await expect(page.getByText("RH D4 B4 · LH G3"), "the cue names the first notes").toBeVisible();
  await expect(page.locator("#library"), "a piece's practice hides the pieces").toBeHidden();
  await shot(page, "1-ready");

  await test.step("Stop before the take starts goes back without recording", async () => {
    // At once, while the score is still being engraved large.
    await page.evaluate(() => {
      document.querySelector<HTMLElement>("#panel .record")!.click();
      document.querySelector<HTMLElement>("#panel .stop")!.click();
    });
    // Nothing is to happen: long enough for a take to have started.
    await page.waitForTimeout(1500);
    await expect(page.locator("#panel .record")).toBeVisible();
    await expect(page.locator(".count .beat")).toHaveCount(0);
    expect(await calls(page, "startTake")).toEqual([]);
  });

  await test.step("Record: a count-in, then the take ends by itself", async () => {
    const scoreWidth = await page.locator("#score").evaluate((e) => e.clientWidth);
    const staffHeight = () => page.locator('#score g.measure[data-n="5"]').evaluate((m) => m.querySelector("g.staff")!.getBoundingClientRect().height);
    const normalStaff = await staffHeight();
    // The score as engraved before the take, to see it is kept, not engraved again.
    await page.locator("#score .pages").evaluate((p) => ((p as HTMLElement).dataset.before = "take"));
    await page.keyboard.press("Space");
    await page.waitForSelector(".count .beat.now");
    // The strip is made once a take: Stop stays the same button throughout.
    await page.locator("#panel .stop").evaluate((b) => ((b as HTMLElement).dataset.kept = "1"));
    await expect(page.locator("#topbar"), "during a take the top bar is hidden").toBeHidden();
    expect(await page.locator("#score").evaluate((e) => e.clientWidth), "and the score takes the window's width").toBeGreaterThan(scoreWidth + 300);
    expect(await staffHeight(), "engraved larger").toBeGreaterThan(normalStaff * 1.4);
    const barsShown = () => page.locator("#score g.measure").evaluateAll((ms) => ms.map((m) => m.getAttribute("data-n")).join(","));
    expect(await barsShown(), "with the segment's bars only").toBe("5,6,7,8");
    await shot(page, "2-count-in");
    // The bar being played is marked on the score and named in the panel.
    const nowBar = () => page.locator("#score .now-bar").evaluate((r) => r.closest("g.measure")!.getAttribute("data-n"));
    await page.waitForSelector("#score .now-bar");
    expect([await nowBar(), await page.locator(".bar-label").textContent()], "bar 5 is marked when the segment starts").toEqual(["5", "Bar 5"]);
    await shot(page, "2b-bar-5");
    await expect(page.locator(".bar-label")).toHaveText("Bar 6");
    expect(await nowBar(), "the mark moves on to bar 6").toBe("6");
    await expect(page.locator("#score .now-bar"), "and is on one bar only").toHaveCount(1);
    await expect(page.locator('#panel .stop[data-kept="1"]'), "the strip above the score is updated in place").toHaveCount(1);
    // Nobody presses Stop: the take ends after bar 8, and the report comes at once.
    await page.waitForSelector(".verdict");
    await expect(page.locator("#score .now-bar"), "the mark is gone once the take ends").toHaveCount(0);
    await expect(page.locator("#topbar"), "and the top bar is back").toBeVisible();
    expect(await staffHeight(), "with the whole score at its usual size").toBeLessThan(normalStaff * 1.05);
    expect(await page.locator("#score g.measure").count()).toBeGreaterThan(8);
    await expect(page.locator('#score .pages[data-before="take"]'), "as engraved before the take, not engraved again").toHaveCount(1);
    await page.waitForSelector("text=Wrong grade? Report the take and give your own.");
    expect(await calls(page, "reviewTake"), "a report left alone saves no review").toEqual([]);
    await expect(page.locator("#panel .dispute"), "findings cannot be disputed").toHaveCount(0);
    await expect(page.getByRole("button", { name: "Missed a slip?" }), "nor slips added").toHaveCount(0);
  });

  await test.step("The report colours the notes", async () => {
    await expect(page.locator(".verdict-grade"), "the evaluator's grade is shown").toHaveText("Again");
    await expect(page.locator("#score g.note.n-wrong"), "one note is coloured wrong").toHaveCount(1);
    await expect(page.locator("#score g.note.n-missed"), "one note is coloured missed").toHaveCount(1);
    await expect(page.locator("#score .marker-extra"), "the extra note has a marker").toHaveCount(1);
    await expect(page.locator("#score .marker-hesitation"), "the hesitation has a marker").toHaveCount(1);
    const wrongBar = await page.locator("#score g.note.n-wrong").evaluate((n) => n.closest("g.measure")!.getAttribute("data-n"));
    expect(wrongBar, "the wrong note is in bar 6").toBe("6");
    // A coloured note explains itself without a tooltip: its finding lights up.
    const wrongHead = (await page.locator("#score g.note.n-wrong").boundingBox())!;
    await page.mouse.click(wrongHead.x + wrongHead.width / 2, wrongHead.y + wrongHead.height / 2);
    await expect(page.locator("#panel .finding-wrong_note.lit"), "clicking a coloured note lights its finding in the report").toHaveCount(1);
    await page.locator(".finding-hesitation").click();
  });

  await test.step("Report: the grade, saved at once, and a comment", async () => {
    await page.getByRole("button", { name: "Report", exact: true }).click();
    await page.getByRole("radio", { name: /Hard/ }).click();
    // A grade given in the report is saved as a correction.
    await page.waitForSelector("text=you would give it Hard");
    expect((await calls(page, "reviewTake")).map((args) => args[1]), "the grade is saved as a correction").toEqual(["hard"]);
    await page.getByLabel("Comment").fill("The pause in bar 4 was a page turn.");
    await page.getByRole("button", { name: "Save report" }).click();
    await page.waitForSelector(".report-saved");
    const reports = await calls(page, "reportTake");
    expect(reports.map((r) => r[1]), "the report is saved with the comment").toEqual(["The pause in bar 4 was a page turn."]);
    await expect(page.locator(".report-saved code"), "and the window says where").toContainText("/reports/take-");
    await expect(page.getByRole("button", { name: "Open folder" }), "with a way to open its folder").toBeVisible();
    await shot(page, "3a-report-dialog");
    await page.getByRole("button", { name: "Close", exact: true }).click();
    await shot(page, "4-report");
  });

  await test.step("The tempo along the take, and how far each onset was from a steady pulse", async () => {
    await expect(page.getByRole("heading", { name: "Tempo" }), "the report shows the tempo").toBeVisible();
    const chart = page.locator("#panel svg.tempo-chart");
    expect(await chart.locator(".tempo-line").count(), "with a tempo line").toBeGreaterThanOrEqual(1);
    expect(await chart.locator(".onset").count(), "and a dot per onset").toBeGreaterThan(10);
    await expect(chart.locator(".onset.worst"), "the most uneven onset is ringed").toHaveCount(1);
    await expect(page.getByText(/^Onsets .*Easy (needs|allows)/), "evenness is told against what Easy allows").toBeVisible();
    await page.getByRole("button", { name: /^Most uneven: bar/ }).click();
    await expect(page.locator("#score g.note.flash"), "the most uneven onset can be shown on the score").toHaveCount(1);
    await page.evaluate(() => document.querySelectorAll("#score g.note.flash").forEach((n) => n.classList.remove("flash")));
    await chart.locator(".onset[tabindex='0']").first().focus();
    await page.keyboard.press("Enter");
    await expect(page.locator("#score g.note.flash"), "an onset of the chart can be reached and pressed from the keyboard").toHaveCount(1);
  });

  await test.step("The grade comes back with the take", async () => {
    await page.getByRole("button", { name: "Done", exact: true }).click();
    await page.locator("#panel .take").first().click();
    await page.waitForSelector(".verdict");
    await page.waitForSelector("text=you would give it Hard");
  });

  await test.step("Grades picked while a save is on its way go in the next save, in order", async () => {
    await page.evaluate(() => (window.mock.calls = []));
    await page.getByRole("button", { name: "Report", exact: true }).click();
    await slow(page, "reviewTake", 300);
    await page.getByRole("radio", { name: /Good/ }).click();
    await page.getByRole("radio", { name: /Easy/ }).click();
    await expect(page.getByText("Saving your grade…"), "a save on its way says so").toBeVisible();
    await page.waitForSelector("text=you would give it Easy");
    const ratings = (await calls(page, "reviewTake")).map((args) => args[1]);
    expect(ratings, "two quick corrections are saved one after the other").toEqual(["good", "easy"]);
    // A save that fails puts the grade back as it was last saved.
    await failNext(page, "reviewTake");
    await page.getByRole("radio", { name: /Again/ }).click();
    await page.waitForSelector("#error:not([hidden])");
    await expect(page.getByRole("radio", { name: /Easy/ }), "a failed save puts the grade back").toHaveAttribute("aria-checked", "true");
    await page.locator("#error").getByRole("button", { name: "Dismiss" }).click();
    await slow(page, "reviewTake", 0);
  });
});
