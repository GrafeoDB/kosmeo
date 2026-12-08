import { defineConfig } from "@playwright/test";

// KV_E2E_PORT lets a second checkout run its own demo server beside one already on 5270
export const PORT = Number(process.env.KV_E2E_PORT || 5270);

export default defineConfig({
  testDir: "tests/e2e",
  forbidOnly: !!process.env.CI,
  retries: 0,
  workers: 1,
  reporter: [["list"]],
  // The baselines are renders in Playwright's Linux image, which scripts/e2e.sh runs the tests in everywhere, CI included; the platform in the name keeps a render from elsewhere from matching them
  snapshotPathTemplate: "tests/e2e/__screenshots__/{arg}-{platform}{ext}",
  expect: { toHaveScreenshot: { maxDiffPixelRatio: 0.002, animations: "disabled", caret: "hide" } },
  use: { baseURL: `http://localhost:${PORT}`, deviceScaleFactor: 1, colorScheme: "dark" },
  // The screenshots and the specs' skips read the project's name and width
  projects: [
    { name: "desktop", use: { viewport: { width: 1440, height: 900 } } },
    { name: "phone", use: { viewport: { width: 390, height: 844 } } },
  ],
  webServer: {
    command: `npx vite demo --config vite.config.ts --port ${PORT} --strictPort`,
    url: `http://localhost:${PORT}`,
    // Only a server on a port asked for: by default a server already on 5270 (maybe another checkout's) fails the run
    reuseExistingServer: !process.env.CI && !!process.env.KV_E2E_PORT,
    timeout: 60_000,
  },
});
