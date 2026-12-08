/* eslint-disable @typescript-eslint/no-explicit-any -- the demo's window.__gu hooks */
import { expect, test } from "@playwright/test";

// Each of the kit's presets on both sides, on the demo graph: ThemeProvider's `preset`, the canvases and the DOM
const PRESETS = ["kosmeo", "neutral", "high-contrast", "colour-blind", "print"] as const;

for (const preset of PRESETS) {
  for (const theme of ["dark", "light"] as const) {
    test(`preset ${preset} ${theme} screenshot`, async ({ page }, info) => {
      await page.goto(`/?part=graph&preset=${preset}&theme=${theme}`);
      await page.waitForFunction(() => !!(window as any).__gu?.sigma && document.querySelector(".gu-graph")?.getAttribute("data-layout") === "done");
      await page.evaluate(() => (window as any).__gu.settled());
      await page.evaluate(() => document.fonts.ready);
      await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
      await expect(page.locator(".gu-theme")).toHaveAttribute("data-preset", preset);
      await page.mouse.move(0, 0);
      // A tighter colour threshold than the suite's 0.2: a preset's retune moves pixels by too little for that to see
      await expect(page).toHaveScreenshot(`preset-${preset}-${theme}-${info.project.name}.png`, { threshold: 0.05 });
    });
  }
}
