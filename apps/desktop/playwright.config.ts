import { defineConfig } from "@playwright/test";

// The window in Chromium, against the browser preview's stand-in backend
// (test/mock.ts): `npm run e2e` starts the Vite dev server itself, or uses
// one already running on port 1420. `SHOTS=dir npm run e2e` also saves
// screenshots there.
export default defineConfig({
  testDir: "e2e",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  // Each spec engraves scores with Verovio, which is slow on small machines.
  workers: process.env.CI ? 2 : undefined,
  retries: process.env.CI ? 1 : 0,
  timeout: 120_000,
  expect: { timeout: 15_000 },
  reporter: process.env.CI ? [["list"], ["html", { open: "never" }]] : "list",
  use: {
    baseURL: "http://localhost:1420/",
    browserName: "chromium",
    viewport: { width: 1400, height: 900 },
    deviceScaleFactor: process.env.SHOTS ? 2 : 1,
    trace: "on-first-retry",
  },
  webServer: {
    command: "npm run dev",
    url: "http://localhost:1420/",
    reuseExistingServer: !process.env.CI,
  },
});
