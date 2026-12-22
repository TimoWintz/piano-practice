// Profiles: each player has the pieces they added, and their own takes;
// with several, the window opens by asking who is practising.

import type { Page } from "@playwright/test";
import { expect, openSegment, shot, slow, test } from "./helpers";

/** Players besides Default, before the page loads. */
const players = (page: Page, names: string[]) => page.addInitScript((profiles) => Object.assign(window, { mock: { profiles } }), names);

test("each profile has its own pieces and takes", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto("/");
  await page.locator("#auto").getByRole("radio", { name: "Free play" }).click();
  await page.waitForSelector("#library-list .piece");
  const profileButton = page.locator("#library .profile-open");
  const pieceButtons = async (verb: string) =>
    (await page.locator("#library-list .piece").evaluateAll((ps) => ps.map((p) => p.getAttribute("aria-label") ?? ""))).filter((l) => l.startsWith(verb));
  await expect(profileButton, "the pieces say whose they are").toContainText("Default");
  const defaultAdded = await pieceButtons("Open");
  expect(defaultAdded.some((l) => l.includes("Minuet in G")), "the first profile has its pieces").toBe(true);
  await profileButton.click();
  const sheet = page.locator("#profiles .sheet");
  await expect(sheet, "the profile button opens Profiles").toBeVisible();
  await expect(sheet.locator(".profile"), "there is one profile at first").toHaveCount(1);
  await expect(sheet.locator(".profile.open"), "open").toContainText("Default");
  await sheet.getByRole("button", { name: "+ New profile" }).click();
  await expect(page.locator("#profile-name-input"), "the name box has the focus").toBeFocused();
  await page.keyboard.type("Anna");
  await shot(page, "12-new-profile");
  await sheet.getByRole("button", { name: "Make it and open it" }).click();
  await expect(profileButton).toContainText("Anna");
  await expect(page.locator("#profiles"), "making a profile opens it and closes the sheet").toBeHidden();
  expect(await pieceButtons("Open"), "a new profile has no pieces added").toEqual([]);

  await test.step("A piece added in one profile is added there", async () => {
    await page.getByRole("button", { name: /^Preview Prelude in C/ }).click();
    await page.waitForSelector("#score g.measure");
    await page.getByRole("button", { name: /^Add this piece/ }).click();
    await expect(page.locator("#topbar .seg-line"), "and opens on its first segment").toHaveText(/^Bars 1–4/);
    await page.getByRole("button", { name: "‹ Pieces" }).click();
    await page.waitForSelector('#library-list .piece[aria-label^="Open Prelude in C"]');
    expect(await pieceButtons("Open")).toHaveLength(1);
    await shot(page, "13-profile-pieces");
  });

  await test.step("Back to the first: its pieces, without the one added for Anna", async () => {
    await profileButton.click();
    expect((await sheet.locator(".profile").allTextContents()).map((t) => t.replace(/Open$/, "")), "the first profile comes first, then the others").toEqual(["DDefault", "AAnna"]);
    await sheet.getByRole("button", { name: /Default/ }).click();
    await expect(profileButton).toContainText("Default");
    expect(await pieceButtons("Open"), "the first profile keeps its own pieces").toEqual(defaultAdded);
    expect((await pieceButtons("Preview")).some((l) => l.startsWith("Preview Prelude in C")), "and not the ones another profile added").toBe(true);
  });

  await test.step("No profile change during a take, nor before a correction is saved", async () => {
    await openSegment(page, "Minuet in G", "Bars 5–8");
    await page.keyboard.press("Space");
    await page.waitForSelector(".count .beat");
    expect((await profileButton.isVisible()) || !(await page.locator("#profiles").isHidden()), "a take leaves no way to change profile").toBe(false);
    await page.waitForSelector(".verdict");
    // One asked for while a correction is being saved waits for it, so the
    // correction stays with its own take.
    await page.getByRole("button", { name: "Report", exact: true }).click();
    const other = page.locator('#panel .rating[aria-checked="false"]').first();
    const grade = (await other.locator("strong").textContent())!;
    await slow(page, "reviewTake", 1200);
    await other.click();
    await page.getByRole("button", { name: "‹ Pieces" }).click();
    await profileButton.click();
    await sheet.getByRole("button", { name: /Anna/ }).click();
    await expect(sheet.getByRole("button", { name: /Anna/ }), "the profiles wait while a correction is saved").toBeDisabled();
    await expect(profileButton).toContainText("Anna");
    await expect(page.locator("#error"), "the correction was saved before the profile changed").toBeHidden();
    await slow(page, "reviewTake", 0);
    await profileButton.click();
    await sheet.getByRole("button", { name: /Default/ }).click();
    await expect(profileButton).toContainText("Default");
    await expect(profileButton, "after a change the profile button has the focus").toBeFocused();
    await openSegment(page, "Minuet in G", "Bars 5–8");
    await page.locator("#panel .take").first().click();
    await page.waitForSelector(".verdict");
    await expect(page.getByText(`you would give it ${grade}`), "and it is kept with its take").toBeVisible();
    await page.getByRole("button", { name: "‹ Pieces" }).click();
  });

  await test.step("Names are unique; the open profile can be renamed", async () => {
    await profileButton.click();
    await sheet.getByRole("button", { name: "+ New profile" }).click();
    await page.keyboard.type("anna");
    await page.keyboard.press("Enter");
    await expect(page.locator("#profiles .notice[role=alert]"), "a name already taken is refused").toContainText("already a profile");
    await sheet.getByRole("button", { name: "Cancel" }).click();
    await expect(sheet.getByRole("button", { name: "+ New profile" }), "Cancel gives the focus back to the button that opened the name box").toBeFocused();
    await sheet.getByRole("button", { name: "Rename Default" }).click();
    await page.locator("#profile-name-input").fill("Tim");
    await page.keyboard.press("Enter");
    await expect(profileButton).toContainText("Tim");
    await expect(sheet.locator(".profile.open"), "renaming changes the name, not the pieces").toContainText("Tim");
    await shot(page, "14-profiles");
    await page.keyboard.press("Escape");
    await expect(page.locator("#profiles"), "Escape closes Profiles").toBeHidden();
  });
});

test("with several profiles, the window opens by asking who is practising", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await players(page, ["Anna", "Ben"]);
  await page.goto("/");
  const splash = page.locator("#splash");
  await splash.locator(".profile").first().waitFor();
  expect(await splash.locator(".profile").allTextContents(), "the profiles are offered at start, the last one marked").toEqual(["DDefaultLast time", "AAnna", "BBen"]);
  await expect(splash.locator('.profile[data-profile="default"]'), "the one used last has the focus").toBeFocused();
  expect(await page.locator("#app").evaluate((e) => (e as HTMLElement).inert), "the window under it waits").toBe(true);
  await shot(page, "15-splash");
  await page.keyboard.press("ArrowDown");
  await expect(splash.locator('.profile[data-profile="anna"]'), "the arrows move between the names").toBeFocused();
  await page.keyboard.press("Enter");
  await splash.waitFor({ state: "hidden" });
  await expect(page.locator("#auto .profile-open")).toContainText("Anna");
  expect(await page.locator("#app").evaluate((e) => (e as HTMLElement).inert), "picking a profile opens it").toBe(false);
  await page.locator("#auto").getByRole("radio", { name: "Free play" }).click();
  await page.waitForSelector("#library-list .piece");
  await expect(page.locator('#library-list .piece[aria-label^="Open"]'), "with that profile's pieces").toHaveCount(0);
});

test("picking the profile already open goes straight in", async ({ page }) => {
  await players(page, ["Anna"]);
  await page.goto("/");
  await page.locator("#splash").getByRole("button", { name: /Default/ }).click();
  await expect(page.locator("#auto .profile-open")).toContainText("Default");
  await expect(page.locator("#splash")).toBeHidden();
});
