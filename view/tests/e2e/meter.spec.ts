import { expect, test, type Page } from "@playwright/test";

// &meter=1: the line at the stage's foot on how kosmeo laid the graph out. Its time differs per run, so no screenshot

const LINE = /^(classic|kosmeo) · (GPU|CPU) · \d+(\.\d)? m?s( · stopped early)?$/;

const shown = async (page: Page) => {
  const meter = page.locator(".gu-graph-meter:not([data-waiting])");
  await expect(meter).toHaveText(LINE);
  return meter;
};

test("the meter says how the layout ran, under the legend and clear of every other float, down to 320px", async ({ page }) => {
  for (const width of [1440, 390, 320]) {
    await page.setViewportSize({ width, height: 700 });
    await page.goto("/?part=graph&meter=1&legend=1&cap=1&interact=1&nodes=1200&edges=2400");
    await expect(page.locator(".gu-graph[data-layout=done]")).toBeVisible({ timeout: 30_000 });
    await expect(await shown(page)).toContainText("stopped early");
    const floats = await page.evaluate(() =>
      [".gu-graph-meter", ".gu-legend", ".gu-zoom", ".gu-box-toggle", ".gu-lasso-toggle", ".gu-view-switch"].map(
        (s) => [s, document.querySelector(s)!.getBoundingClientRect().toJSON() as DOMRect] as const,
      ),
    );
    const [[, meter], ...others] = floats;
    for (const [name, b] of others) {
      const over = meter.left < b.right && b.left < meter.right && meter.top < b.bottom && b.top < meter.bottom;
      expect(over, `${width}: over ${name}`).toBe(false);
    }
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const run = await page.evaluate(() => (window as any).__gu.drawing().run);
    expect(run).toMatchObject({ preset: "classic", cut: true });
    expect(run.ms).toBeGreaterThan(0);
  }
});

test("in 3D the meter is clear of Fly and Fit, down to 320px", async ({ page }) => {
  for (const width of [1440, 320]) {
    await page.setViewportSize({ width, height: 700 });
    await page.goto("/?part=graph3d&meter=1");
    const meter = (await (await shown(page)).boundingBox())!;
    const controls = (await page.locator(".gu-graph3d-controls").boundingBox())!;
    expect(meter.x + meter.width).toBeLessThanOrEqual(controls.x);
  }
});

test("without the prop there is no meter, and drawing() still says how the layout ran; a layout without kosmeo has none", async ({ page }) => {
  await page.goto("/?part=graph");
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const run = () => page.evaluate(() => (window as any).__gu?.drawing?.().run);
  await expect.poll(run).toMatchObject({ preset: "classic", cut: false });
  await expect(page.locator(".gu-graph-meter")).toHaveCount(0);
  await page.goto("/?part=graph&meter=1&layout=circular");
  await expect(page.locator(".gu-graph[data-layout=done]")).toBeVisible();
  expect(await run()).toBeNull();
  await expect(page.locator(".gu-graph-meter")).toHaveCount(0);
});
