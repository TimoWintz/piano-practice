import { defineConfig } from "vite";

// Tauri serves the dev build on a fixed port and reads `dist` for releases.
export default defineConfig({
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    // The browser preview (`npm run dev` without Tauri) reads test fixtures.
    fs: { allow: [".."] },
  },
  envPrefix: ["VITE_", "TAURI_ENV_"],
  build: {
    target: "es2022",
    outDir: "dist",
    chunkSizeWarningLimit: 12000,
  },
  test: {
    include: ["test/**/*.test.ts"],
    testTimeout: 60000,
  },
} as never);
