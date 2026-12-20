// What the end-to-end specs share. Every page logs the sounds it starts and
// notes when the list of pieces shows up empty, and each test fails on an
// error in the page. The backend is the browser preview's (test/mock.ts);
// `window.mock` shows the calls made to it, and slows or fails them.

import { test as base, expect, type Locator, type Page } from "@playwright/test";
import type { Backend } from "../src/api";
import type { MockHooks } from "../test/mock";

declare global {
  interface Window {
    /** Every sound the window started: [time, frequency]. */
    sounds: [number, number][];
    /** How often the list of pieces showed up saying nothing matches. */
    emptyLists: number;
    mock: MockHooks;
  }
}

function instrument() {
  window.sounds = [];
  const start = OscillatorNode.prototype.start;
  OscillatorNode.prototype.start = function (this: OscillatorNode, ...args: Parameters<OscillatorNode["start"]>) {
    window.sounds.push([performance.now(), this.frequency.value]);
    return start.apply(this, args);
  };
  // With no filter on, the list never says nothing matches, not even for a
  // moment while the library is fetched again.
  window.emptyLists = 0;
  new MutationObserver((records) => {
    for (const r of records) for (const n of r.addedNodes) if (n instanceof Element && n.classList.contains("empty")) window.emptyLists++;
  }).observe(document, { childList: true, subtree: true });
}

export const test = base.extend({
  page: async ({ page }, use) => {
    const errors: string[] = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    page.on("console", (m) => {
      if (m.type() === "error") errors.push(m.text());
    });
    await page.addInitScript(instrument);
    await use(page);
    expect(errors, "no errors in the page").toEqual([]);
    expect(await page.evaluate(() => window.emptyLists), "the list of pieces never showed up empty").toBe(0);
  },
});

export { expect };

/** With SHOTS=dir, a screenshot of the page there. */
export async function shot(page: Page, name: string) {
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/${name}.png` });
}

/** The arguments of each call to the backend's `method`, in order. */
export function calls(page: Page, method: keyof Backend): Promise<unknown[][]> {
  return page.evaluate((m) => window.mock.calls.filter((c) => c.method === m).map((c) => c.args), method);
}

/** The take asked for last. */
export async function lastTake(page: Page): Promise<{ tempo: number | null; wait: boolean; cold: boolean; metronome: boolean; count_in: number }> {
  const asked = await calls(page, "startTake");
  return asked[asked.length - 1][0] as never;
}

/** Calls to `method` take this long from now on (0: no longer). */
export function slow(page: Page, method: keyof Backend, ms: number) {
  return page.evaluate(([m, t]) => (window.mock.delay[m] = t), [method, ms] as const);
}

/** The next call to `method` fails. */
export function failNext(page: Page, method: keyof Backend) {
  return page.evaluate((m) => window.mock.fail.push(m), method);
}

/** Open a piece from the pieces screen, and one of its segments from the
 * tabs. */
export async function openSegment(page: Page, piece: string, bars?: string, click = (l: Locator) => l.click()) {
  // The window opens on Auto schedule: pieces are opened in Free play.
  if (await page.locator("#auto").isVisible()) await click(page.locator("#auto").getByRole("radio", { name: "Free play" }));
  if (await page.locator("#topbar .back").isVisible()) await click(page.getByRole("button", { name: "‹ Pieces" }));
  await click(page.getByRole("button", { name: new RegExp(`^Open ${piece}`) }));
  await page.waitForSelector("#topbar h2");
  if (bars) {
    const tab = page.locator("#topbar .tab", { hasText: bars });
    if ((await tab.getAttribute("aria-pressed")) !== "true") await click(tab);
    await expect(page.locator("#topbar .seg-line")).toHaveText(new RegExp(`^${bars}`));
  }
  await page.waitForSelector("#score g.measure");
}
