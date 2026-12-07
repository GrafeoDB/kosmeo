import { defineConfig } from "@playwright/test";

// KV_E2E_PORT lets a second checkout run its own demo server beside one already on 5270
const PORT = Number(process.env.KV_E2E_PORT || 5270);

export default defineConfig({
  testDir: "tests/e2e",
  forbidOnly: !!process.env.CI,
  retries: 0,
  workers: 1,
  reporter: [["list"]],
  // The baselines are Linux renders (CI, or Docker through scripts/e2e.sh); the platform in the name keeps a render from elsewhere from matching them
  snapshotPathTemplate: "tests/e2e/__screenshots__/{arg}-{platform}{ext}",
  expect: { toHaveScreenshot: { maxDiffPixelRatio: 0.002, animations: "disabled", caret: "hide" } },
  use: { baseURL: `http://localhost:${PORT}`, viewport: { width: 800, height: 600 }, deviceScaleFactor: 1 },
  webServer: {
    command: `npx vite demo --config vite.config.ts --port ${PORT} --strictPort`,
    url: `http://localhost:${PORT}`,
    // Only a server on a port asked for: by default a server already on 5270 (maybe another checkout's) fails the run
    reuseExistingServer: !process.env.CI && !!process.env.KV_E2E_PORT,
    timeout: 60_000,
  },
});
