// A touchscreen: taps, a finger's tolerance on the score, and several
// fingers on the piano at once.

import type { Locator } from "@playwright/test";
import { expect, openSegment, shot, test } from "./helpers";

test.use({ viewport: { width: 1180, height: 820 }, hasTouch: true });

test("taps, a finger beside a note, and several fingers on the piano", async ({ page }) => {
  const tap = async (locator: Locator) => {
    await locator.scrollIntoViewIfNeeded();
    const b = (await locator.boundingBox())!;
    await page.touchscreen.tap(b.x + b.width / 2, b.y + b.height / 2);
  };
  await page.goto("/");
  await openSegment(page, "The Reaper", "Bars 5–8", tap);
  await tap(page.getByText("Take options"));
  const tempo = page.getByRole("group", { name: "Tempo" });
  const target = Number(await tempo.locator("strong").textContent());
  await tap(tempo.getByRole("button", { name: "Faster" }));
  await expect(tempo.locator("strong"), "a tap on + steps the tempo once").toHaveText(String(target + 2));
  await tap(page.getByRole("button", { name: `Back to ${target}` }));
  await tap(page.getByRole("button", { name: "Record" }));
  await page.waitForSelector(".verdict");
  await tap(page.getByRole("button", { name: "Missed a slip?" }));
  await tap(page.getByRole("radio", { name: "Wrong note", exact: true }));
  // A finger lands beside the first beat, further off than a mouse may miss
  // by: a point in bar 6, 18 to 28 px from it, where it is still the nearest.
  const spot = await page.evaluate(() => {
    const m = document.querySelectorAll("#score g.measure")[5];
    const notes = [...m.querySelectorAll("g.note")];
    const first = m.querySelector("g.staff g.note")!;
    const r = first.getBoundingClientRect();
    const bar = m.getBoundingClientRect();
    const dist = (el: Element, x: number, y: number) => {
      const r = el.getBoundingClientRect();
      return Math.hypot(Math.max(r.left - x, 0, x - r.right), Math.max(r.top - y, 0, y - r.bottom));
    };
    const cx = (r.left + r.right) / 2;
    const cy = (r.top + r.bottom) / 2;
    for (let d = 18; d <= 40; d += 2) {
      for (let a = 0; a < 360; a += 15) {
        const x = cx + d * Math.cos((a * Math.PI) / 180);
        const y = cy + d * Math.sin((a * Math.PI) / 180);
        if (x < bar.left || x > bar.right || y < bar.top || y > bar.bottom) continue;
        const own = dist(first, x, y);
        if (own < 18 || own > 28) continue;
        // Notes engraved in the same column (a chord, the other hand) share its beat.
        const sameBeat = (n: Element) => Math.abs(n.getBoundingClientRect().left - r.left) < 2;
        if (notes.every((n) => sameBeat(n) || dist(n, x, y) > own + 1)) return { x, y };
      }
    }
    return null;
  });
  expect(spot, "there is a spot near the first note of bar 6 to tap").not.toBeNull();
  await page.touchscreen.tap(spot!.x, spot!.y);
  await expect(page.getByText("Wrong note, bar 6 beat 1"), "a tap near a note places the slip on it").toBeVisible();
  await tap(page.getByRole("button", { name: /^Remove Wrong note/ }));
  await expect(page.getByText("Wrong note, bar 6 beat 1"), "and the slip's button removes it").toHaveCount(0);
  await tap(page.getByRole("button", { name: "Done adding" }));
  await tap(page.getByRole("button", { name: "Done", exact: true }));
  await tap(page.getByRole("button", { name: "Settings" }));
  await tap(page.getByText("Computer keyboard instead of the piano"));
  await expect(page.locator("#keyboard"), "a tap on the switch's label turns keyboard mode on").toBeVisible();
  await tap(page.getByRole("button", { name: "Done" }));
  await expect(page.locator("#settings"), "Done closes Settings").toBeHidden();
  await shot(page, "10-touch");
  await page.evaluate(() => (window.sounds = []));
  await tap(page.locator('#keyboard .pkey[data-pitch="69"]'));
  expect(Math.abs((await page.evaluate(() => window.sounds.at(-1)?.[1] ?? 0)) - 440), "a tap on a key sounds it").toBeLessThan(0.01);

  // Two fingers: two keys sound together; one slides to the next key.
  const fingers = await page.evaluate(() => {
    const key = (p: number) => document.querySelector(`#keyboard .pkey[data-pitch="${p}"]`)!;
    const at = (p: number) => {
      const r = key(p).getBoundingClientRect();
      return { clientX: r.left + r.width / 2, clientY: r.bottom - 10 };
    };
    const send = (type: string, id: number, p: number, target = key(p)) =>
      target.dispatchEvent(new PointerEvent(type, { pointerId: id, pointerType: "touch", isPrimary: id === 1, bubbles: true, cancelable: true, ...at(p) }));
    const down = () => [...document.querySelectorAll<HTMLElement>("#keyboard .pkey.down")].map((k) => Number(k.dataset.pitch));
    window.sounds = [];
    send("pointerdown", 1, 60);
    send("pointerdown", 2, 64);
    const both = down();
    send("pointermove", 2, 65, key(64));
    const slid = down();
    send("pointerdown", 3, 60);
    send("pointerup", 1, 60);
    const shared = down();
    send("pointerup", 2, 65);
    send("pointerup", 3, 60);
    return { both, slid, shared, none: down(), sounds: window.sounds.length };
  });
  expect(fingers.both, "two fingers hold two keys").toEqual([60, 64]);
  expect(fingers.slid, "a finger slides onto the next key").toEqual([60, 65]);
  expect(fingers.shared, "a key two fingers hold sounds on when one of them lifts").toEqual([60, 65]);
  expect(fingers.none, "all keys lift").toEqual([]);
  expect(fingers.sounds, "and three notes sounded").toBe(3);
  // The C labels on the keys keep their small size beside the octave buttons,
  // and Take options still shows its disclosure triangle.
  await expect(page.locator('#keyboard .pkey[data-pitch="60"] .octave'), "the keys' C labels stay small").toHaveCSS("font-size", "12px");
  await expect(page.locator(".options summary"), "the options summary keeps its triangle").toHaveCSS("display", "list-item");

  // In a narrower window the panel narrows, and the tempo still fits.
  await page.setViewportSize({ width: 1024, height: 768 });
  await page.waitForFunction(() => document.querySelector("#panel")!.clientWidth < 340);
  const fit = await page.evaluate(() => {
    const panel = document.querySelector("#panel")!;
    const stepper = document.querySelector(".stepper")!.getBoundingClientRect();
    return { scroll: panel.scrollWidth, width: panel.clientWidth, right: stepper.right, edge: panel.getBoundingClientRect().right };
  });
  expect(fit.scroll <= fit.width && fit.right <= fit.edge, `the tempo stepper fits a narrow panel (${JSON.stringify(fit)})`).toBe(true);
  await shot(page, "11-narrow");
});
