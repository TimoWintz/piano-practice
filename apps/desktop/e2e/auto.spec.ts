// Auto schedule: the home screen, a short session with its escape hatches,
// a run-dry session with extras, Free play's practice-status and archive
// controls, and a session found again after a reload.

import { type Page } from "@playwright/test";
import { calls, expect, lastTake, openSegment, shot, test } from "./helpers";

const card = (page: Page, text: string) => page.locator("#auto .auto-card", { hasText: text });

/** Record the step on offer, stop once the take is under way, and wait for
 * its report; the take as asked for. */
async function playStep(page: Page, button = "Record") {
  const started = (await calls(page, "startTake")).length;
  await page.locator("#panel").getByRole("button", { name: button, exact: true }).click();
  await page.waitForSelector(".recbar .stop");
  await expect.poll(async () => (await calls(page, "startTake")).length).toBe(started + 1);
  await page.locator(".recbar .stop").click();
  await page.waitForSelector("#panel .verdict");
  return lastTake(page);
}

/** Mark a piece Active on its card in Free play, and go back to Auto schedule. */
async function activate(page: Page, piece: string) {
  await page.locator("#auto").getByRole("radio", { name: "Free play" }).click();
  await page.waitForSelector("#library-list .piece");
  await page.locator("#library-list .piece-card", { hasText: piece }).getByRole("radio", { name: /: Active$/ }).click();
  await expect(page.locator("#library-list .piece-card", { hasText: piece }).getByRole("radio", { name: /: Active$/ })).toHaveAttribute("aria-checked", "true");
  await page.locator("#library").getByRole("radio", { name: "Auto schedule" }).click();
  await page.waitForSelector("#auto .health");
}

test("Auto schedule: a piece's status, a session and its escape hatches, then extras", async ({ page }) => {
  await page.goto("/");
  await page.waitForSelector("#auto h2");
  await expect(card(page, "Everything is paused"), "with every piece paused, Auto schedule says so").toBeVisible();
  await expect(page.getByRole("button", { name: "Start session" }), "and has no session to start").toBeDisabled();
  await expect(page.locator("#auto"), "no streaks or overdue counts").not.toContainText(/streak|overdue/i);
  await shot(page, "20-auto-empty");

  await test.step("Free play: a piece's status on its card and above its score; archive and restore its bars", async () => {
    await page.locator("#auto").getByRole("radio", { name: "Free play" }).click();
    await page.waitForSelector("#library-list .piece");
    const reaperCard = page.locator("#library-list .piece-card", { hasText: "Minuet in G" });
    await reaperCard.getByRole("radio", { name: /: Active$/ }).click();
    await expect(reaperCard.getByRole("radio", { name: /: Active$/ }), "a piece card sets its practice status").toHaveAttribute("aria-checked", "true");
    await openSegment(page, "Minuet in G", "Bars 1–4");
    await expect(page.locator("#topbar .status-control").getByRole("radio", { name: /: Active$/ }), "the piece's header shows its status too").toHaveAttribute("aria-checked", "true");
    await shot(page, "21-free-status");
    const archive = page.locator("#panel .segment-tools button").first();
    await expect(archive, "the open segment can be archived").toHaveText("Archive bars 1–4");
    await archive.click();
    await expect(archive, "archiving asks first").toHaveText("Archive? Tap again");
    await archive.click();
    await page.waitForSelector("#panel .restore");
    await expect(page.locator("#topbar .tab", { hasText: "Bars 1–4" }), "an archived segment's tab goes").toHaveCount(0);
    await page.getByRole("button", { name: "Restore bars 1–4" }).click();
    await expect(page.locator("#topbar .seg-line")).toHaveText(/^Bars 1–4/);
    await expect(page.locator("#panel .restore"), "and comes back when restored").toHaveCount(0);
  });

  await test.step("The home: a second piece made Active, the week, the repertoire's health", async () => {
    await page.getByRole("button", { name: "‹ Pieces" }).click();
    await page.locator("#library").getByRole("radio", { name: "Auto schedule" }).click();
    await page.waitForSelector("#auto .health");
    await page.locator("#auto .auto-pieces li", { hasText: "Five-finger" }).getByRole("radio", { name: /: Active$/ }).click();
    await expect(page.locator("#auto .auto-pieces li:nth-child(2) [aria-checked='true']")).toHaveText("Active");
    await expect(card(page, "Your repertoire").getByText("this week"), "the home shows the week's minutes").toBeVisible();
    await expect(card(page, "Your repertoire").locator(".health-cell strong"), "and the repertoire's health: learning, solid, needs refresh").toHaveCount(4);
    await page.getByRole("radiogroup", { name: "Time budget" }).getByRole("radio", { name: "10 min" }).click();
    await shot(page, "22-auto-home");
    await page.getByRole("button", { name: "Start session" }).click();
  });

  const stepCard = page.locator("#panel .step-card");
  await test.step("1. The opener: a cold review, metronome off", async () => {
    await stepCard.waitFor();
    await page.waitForSelector("#score g.measure");
    await expect(stepCard, "the session opens with a cold review and says why").toContainText("Opener · Cold review");
    await expect(page.locator("#session-clock"), "the time left shows above the score").toHaveText(/^(10:00|9:5\d) left$/);
    await expect(page.getByRole("progressbar", { name: "Session time used" }), "with how much is used").toBeVisible();
    await shot(page, "23-session-opener");
    expect(await playStep(page), "the cold review is asked for cold, without the metronome").toMatchObject({ cold: true, metronome: false, wait: false });
    await expect(page.getByRole("button", { name: "Continue ›" }), "its report shows, with Continue").toBeVisible();
    await expect(page.locator("#topbar .session-meta"), "the take is counted").toContainText("1 take");
    await expect(page.locator("#topbar .seg-line"), "above its report the bar still names the step played").toHaveText(/^Bars 1–4/);
    await expect(page.getByRole("button", { name: "Record again" })).toHaveCount(0);
    await shot(page, "24-session-report");
    await page.getByRole("button", { name: "Continue ›" }).click();
  });

  await test.step("2. Acquisition at both hands 60 %, wait mode suggested but off", async () => {
    await expect(stepCard).toContainText("wait mode suggested");
    await expect(page.getByLabel("Wait mode (suggested)"), "a suggested wait mode is left to the player").not.toBeChecked();
    await page.locator(".session-toggles .toggle", { hasText: "Wait mode" }).click();
    await expect(page.getByLabel("Wait mode (suggested)"), "who can switch it on").toBeChecked();
    await expect(page.locator("#topbar .seg-line"), "at both hands, 60%").toContainText("Both hands · 60%");
    // The target tempo, inline: the plan follows.
    const target = Number(await page.locator(".session-tempo strong").textContent());
    await page.getByRole("button", { name: "Faster target" }).click();
    await expect(page.locator(".session-tempo strong")).toHaveText(String(target + 2));
    expect((await calls(page, "sessionAct")).some(([a]) => (a as { action: string }).action === "tempo"), "a new target tempo re-plans").toBe(true);
    await expect(stepCard, "on the same segment").toContainText("Acquisition");
    await shot(page, "25-session-wait");
    expect(await playStep(page), "the take is played in wait mode").toMatchObject({ wait: true, cold: false, count_in: 0 });
    await page.getByRole("button", { name: "Continue ›" }).click();
    await expect(stepCard).toContainText("Both 60%");
    await expect(stepCard).not.toContainText("wait mode suggested");
    await expect(page.getByLabel("Wait mode"), "after a wait-mode pass: timed 60% again").not.toBeChecked();
    await expect(page.getByLabel("Metronome"), "and the metronome stays off until it is switched on").not.toBeChecked();
    await page.locator(".session-toggles .toggle", { hasText: "Metronome" }).click();
    await expect(page.getByLabel("Metronome"), "it can be switched on").toBeChecked();
    // Step down, then skip for today.
    await page.getByRole("button", { name: "‹ Step down" }).click();
    await expect(stepCard).toContainText("(chosen)");
    await expect(page.locator("#panel .ladder [aria-checked='true']"), "Step down picks the step below").toHaveText("LH 80%");
    await expect(page.getByLabel("Metronome"), "a new step starts with it off again").not.toBeChecked();
    await page.getByRole("button", { name: "Next item · skip for today" }).click();
  });

  await test.step("3. A new segment: a cold probe, or straight onto the ladder", async () => {
    await expect(stepCard).toContainText("New segment");
    await expect(page.getByRole("button", { name: "Start on ladder" }), "a new segment offers its cold probe, and Start on ladder").toBeVisible();
    await shot(page, "26-session-probe");
    await page.getByRole("button", { name: "Start on ladder" }).click();
    await expect(page.locator("#panel .ladder [aria-checked='true']")).toHaveText("RH 60%");
    await expect(page.locator("#topbar .seg-line"), "Start on ladder goes to its bottom step").toContainText("Right hand · 60%");
    await page.getByRole("button", { name: "Next item · skip for today" }).click();
  });

  await test.step("4. The closer: a play-through, or finish now", async () => {
    await expect(stepCard).toContainText("To finish");
    await expect(page.getByRole("button", { name: "Finish now" }), "the closer can be played or left").toBeVisible();
    await shot(page, "27-session-closer");
    expect(await playStep(page, "Play it"), "the play-through is a warm take, and its report shows").toMatchObject({ cold: false, metronome: false });
    await page.getByRole("button", { name: "Continue ›" }).click();
    await expect(card(page, "That's the session"), "the session ends after the closer").toContainText("3 takes");
    await page.getByRole("button", { name: "Finish" }).click();
    await card(page, "How long do you have?").waitFor();
    await expect(page.getByText("2 items skipped for today."), "the skips last the day").toBeVisible();
  });

  await test.step("A second session that day: all caught up, with extras to pick", async () => {
    await page.getByRole("button", { name: "Start session" }).click();
    await card(page, "All caught up for today").waitFor();
    const extras = await page.locator("#auto .extra strong").allTextContents();
    expect(extras.includes("A play-through") && !extras.includes("More warm practice"), `a session that runs dry offers extras, none skipped today (${extras})`).toBe(true);
    await expect(stepCard, "and starts none of them").toBeHidden();
    await shot(page, "28-run-dry");
    await page.locator("#auto .extra", { hasText: "A play-through" }).click();
    await expect(stepCard, "an extra starts when picked").toContainText("Extra · Play-through");
    const skips = (await calls(page, "sessionAct")).filter(([a]) => (a as { action: string }).action === "skip");
    expect(skips, "two items were skipped").toHaveLength(2);
    await page.getByRole("button", { name: "End session" }).click();
    await card(page, "How long do you have?").waitFor();
  });
});

test("a session under way is found again after a reload", async ({ page }) => {
  await page.goto("/");
  await activate(page, "Minuet in G");
  await page.getByRole("radiogroup", { name: "Time budget" }).getByRole("radio", { name: "10 min" }).click();
  await page.getByRole("button", { name: "Start session" }).click();
  const stepCard = page.locator("#panel .step-card");
  await expect(stepCard).toContainText("Opener · Cold review");
  await playStep(page);
  await page.getByRole("button", { name: "Continue ›" }).click();
  await expect(stepCard).toContainText("wait mode suggested");

  await page.reload();
  const underWay = card(page, "Session under way");
  await expect(underWay, "the home offers the session under way, with its take").toContainText(/9:\d\d left · 1 take/);
  await underWay.getByRole("button", { name: "Resume" }).click();
  await expect(stepCard, "it goes on where it was").toContainText("Acquisition");
  await expect(page.locator("#topbar .session-meta"), "with its take").toContainText("1 take");
  await expect(page.locator("#session-clock"), "and its time").toHaveText(/^9:\d\d left$/);
  await page.locator("#topbar").getByRole("button", { name: "End session" }).click();
  await card(page, "How long do you have?").waitFor();
  await page.reload();
  await card(page, "How long do you have?").waitFor();
  await expect(stepCard, "an ended session stays ended").toBeHidden();
  // The take is still there, in Free play too.
  await openSegment(page, "Minuet in G", "Bars 1–4");
  await expect(page.locator("#topbar").getByRole("button", { name: /^Bars 1–4 Last: / }), "and so is its take").toBeVisible();
});
