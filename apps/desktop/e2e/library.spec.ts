// The pieces: finding one, previewing one not added yet, and adding it.

import { expect, openSegment, shot, test } from "./helpers";

test("finding a piece: search, a tag, a level, kept over a reload", async ({ page }) => {
  await page.goto("/");
  await openSegment(page, "The Reaper", "Bars 5–8");
  await page.getByRole("button", { name: "‹ Pieces" }).click();
  await expect(page.getByRole("button", { name: /^Back to The Reaper/ }), "the pieces offer the way back to the open one").toBeVisible();
  const titles = page.locator("#library-list .piece-title");
  const search = page.getByRole("searchbox", { name: "Search pieces" });
  await search.fill("BARTOK");
  await expect(titles, "the search ignores case and accents").toHaveText(["Süssünk, süssünk valamit, For Children book 1 no. 1"]);
  await expect(page.locator("#library-count"), "the list says how many pieces match").toHaveText(/^1 of/);
  await page.getByRole("button", { name: "Clear the search" }).click();
  await expect(search, "a button clears the search").toHaveValue("");
  expect(await titles.count()).toBeGreaterThan(3);
  await expect(page.getByRole("button", { name: "Clear the search" }), "and hides with nothing to clear").toBeHidden();
  await expect(page.locator("#library-tags"), "the filters are folded away").toBeHidden();
  await page.getByRole("button", { name: "Filters" }).click();
  await page.locator("#library-tags .tag-toggle", { hasText: "chords" }).click();
  await page.getByRole("button", { name: "Level 2", exact: true }).click();
  await expect(titles, "a tag and a level narrow the list").toHaveText(["Melody, Album for the Young op. 68 no. 1"]);
  await expect(page.locator("#library-filters-count"), "the Filters button counts them").toHaveText("2");
  await shot(page, "8-filter");
  await page.reload();
  // It opens on Auto schedule again; the pieces are in Free play.
  await page.locator("#auto").getByRole("radio", { name: "Free play" }).click();
  await page.waitForSelector("#library-list .piece");
  await expect(titles, "the filter is kept").toHaveCount(1);
  await expect(page.locator('.level-toggle[data-level="2"]')).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("button", { name: "Show all" }).click();
  expect(await titles.count(), "Show all clears it").toBeGreaterThan(3);
  await page.getByRole("button", { name: "Filters" }).click();
  await page.getByRole("radiogroup", { name: "Order" }).getByRole("radio", { name: "Title" }).click();
  await expect(titles.first(), "the pieces sort by title").toHaveText(/^Melody/);
});

test("previewing a piece, then adding it", async ({ page }) => {
  await page.goto("/");
  await page.locator("#auto").getByRole("radio", { name: "Free play" }).click();
  await page.getByRole("button", { name: /^Preview Süssünk/ }).click();
  await expect(page.locator("#score g.measure")).toHaveCount(24);
  await expect(page.locator("#topbar h2"), "the preview shows the piece's score").toHaveText(/^Süssünk/);
  await expect(page.locator("#topbar"), "the heading says it is a preview").toContainText("Preview · Béla Bartók · level 2 · 2/4");
  await expect(page.locator("#score .band"), "nothing is shaded at first").toHaveCount(0);
  await expect(page.locator("#panel .record"), "a preview cannot be recorded").toHaveCount(0);
  await page.locator("#topbar").getByRole("button", { name: /Bars 5–8/ }).click();
  await expect(page.locator("#score .band")).toHaveCount(4);
  const shaded = await page.locator("#score .band").evaluateAll((rs) => rs.map((r) => r.closest("g.measure")!.getAttribute("data-n")));
  expect(shaded, "a segment of the preview is shaded").toEqual(["5", "6", "7", "8"]);
  const add = page.getByRole("button", { name: "Add this piece and open bars 5–8" });
  await expect(add, "the add button says where it goes next").toBeVisible();
  await shot(page, "9-preview");
  await add.click();
  // Added, it opens on the segment shaded in the preview.
  await expect(page.locator("#topbar .seg-line"), "adding a piece opens the segment shaded").toHaveText(/^Bars 5–8/);
  await expect(page.locator("#topbar"), "no longer as a preview").not.toContainText("Preview");
  await expect(page.locator("#panel .record"), "ready to record").toBeVisible();
  await expect(page.locator("#topbar .tab"), "with the piece's seven segments as tabs").toHaveCount(7);
  await page.getByRole("button", { name: "‹ Pieces" }).click();
  await expect(page.getByRole("button", { name: /^Preview Süssünk/ }), "an added piece opens instead of previewing").toHaveCount(0);
  await expect(page.getByRole("button", { name: /^Open Süssünk/ })).toHaveCount(1);
  // From a preview to a segment: the heading and the pieces follow.
  await page.getByRole("button", { name: /^Preview Melody/ }).click();
  await expect(page.locator("#topbar")).toContainText("Preview · Robert Schumann");
  await openSegment(page, "The Reaper", "Bars 1–4");
  await expect(page.locator("#topbar"), "opening a segment leaves the preview's heading").not.toContainText("Preview");
  await page.getByRole("button", { name: "‹ Pieces" }).click();
  const open = await page.locator("#library-list .piece.open").allTextContents();
  expect(open.length > 0 && open.every((t) => t.startsWith("The Reaper")), "and the pieces mark the open one").toBe(true);
});
