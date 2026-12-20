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

// PresetPicker (?part=presets): the kit's five presets and the demo's own, each with its category colours, driving the
// page's ThemeProvider
test("PresetPicker: Tab to it, the arrows open the list and move, Enter picks, and the page takes the preset", async ({ page }) => {
  await page.goto("/?part=presets");
  const picker = page.getByRole("combobox", { name: "Colours" });
  await expect(picker).toHaveText("kosmeo");
  await picker.focus();
  await page.keyboard.press("ArrowDown");
  const list = page.getByRole("listbox");
  await expect(list.getByRole("option")).toHaveText(["kosmeo", "Neutral", "High contrast", "Colour-blind", "Print", "Reversed"]);
  // The list starts on the chosen preset: four down is Print
  for (let i = 0; i < 4; i++) await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(list).toBeHidden();
  await expect(picker).toBeFocused();
  await expect(picker).toHaveText("Print");
  await expect(page.locator(".gu-theme")).toHaveAttribute("data-preset", "print");
});

for (const theme of ["dark", "light"] as const) {
  test(`PresetPicker ${theme} screenshot`, async ({ page }, info) => {
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.goto(`/?part=presets&theme=${theme}`);
    const picker = page.getByRole("combobox", { name: "Colours" });
    await picker.focus();
    await page.keyboard.press("ArrowDown");
    const list = page.getByRole("listbox");
    await expect(list).toBeVisible();
    await page.evaluate(() => document.fonts.ready);
    // The label, the trigger and the open list, with the keyboard's highlight on the chosen preset
    const [a, b] = [await page.locator(".gu-preset-picker").boundingBox(), await list.boundingBox()];
    const [left, top] = [Math.min(a!.x, b!.x) - 8, Math.min(a!.y, b!.y) - 8];
    const clip = {
      x: left,
      y: top,
      width: Math.max(a!.x + a!.width, b!.x + b!.width) + 8 - left,
      height: Math.max(a!.y + a!.height, b!.y + b!.height) + 8 - top,
    };
    await expect(page).toHaveScreenshot(`preset-picker-${theme}-${info.project.name}.png`, { clip });
  });
}
