import { expect, test, type Page } from "@playwright/test";

const legendPage = (theme: string, params = "") => `/?part=graph&theme=${theme}&legend=1${params}`;

async function settled(page: Page) {
  await page.waitForFunction(() => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    return !!(window as any).__gu?.sigma && document.querySelector(".gu-graph")?.getAttribute("data-layout") === "done";
  });
  // The camera fitted and still: a kosmeo layout is done before the fit after it has run
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  await page.evaluate(() => (window as any).__gu.settled());
  await page.evaluate(() => document.fonts.ready);
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
}

for (const theme of ["dark", "light"] as const) {
  test(`legend hidden category ${theme} screenshot`, async ({ page }, info) => {
    await page.goto(legendPage(theme, "&hide=Person"));
    await settled(page);
    await expect(page.getByRole("button", { name: "Hide Person" })).toHaveAttribute("aria-pressed", "true");
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`legend-hidden-${theme}-${info.project.name}.png`);
  });

  test(`legend folded ${theme} screenshot`, async ({ page }, info) => {
    await page.goto(legendPage(theme, "&folded=1"));
    await settled(page);
    await expect(page.getByRole("button", { name: "Legend" })).toHaveAttribute("aria-expanded", "false");
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`legend-folded-${theme}-${info.project.name}.png`);
  });
}

test("the legend hides a category and folds from the keyboard", async ({ page }) => {
  await page.goto(legendPage("dark"));
  await settled(page);
  const hide = page.getByRole("button", { name: "Hide Person" });
  await hide.focus();
  await page.keyboard.press("Space");
  await expect(page.getByRole("button", { name: "Hide Person" })).toHaveAttribute("aria-pressed", "true");
  const shown = () =>
    page.evaluate(() => {
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const { graph, sigma } = (window as any).__gu;
      return graph.filterNodes((id: string) => graph.getNodeAttribute(id, "category") === "Person" && !sigma.getNodeState(id).isHidden).length;
    });
  await expect.poll(shown).toBe(0);
  await page.getByRole("button", { name: "Hide Person" }).press("Enter");
  await expect.poll(shown).toBeGreaterThan(0);

  const fold = page.getByRole("button", { name: "Legend" });
  await fold.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("list", { name: "Legend" })).toBeHidden();
  await expect(fold).toBeFocused();
});

test("every hide and show toggle is a 24 by 24 pixel target at least", async ({ page }) => {
  await page.goto(legendPage("dark", "&hide=Person"));
  await settled(page);
  const toggles = page.getByRole("button", { name: /^(Hide|Show) / });
  expect(await toggles.count()).toBeGreaterThan(1);
  for (const toggle of await toggles.all()) {
    const box = await toggle.boundingBox();
    expect(box, (await toggle.getAttribute("aria-label")) ?? "").not.toBeNull();
    expect(box!.width).toBeGreaterThanOrEqual(24);
    expect(box!.height).toBeGreaterThanOrEqual(24);
  }
});

test("under a tall drawer a legend of 8 labels stays below the view switch, and every swatch scrolls into view", async ({ page }, info) => {
  test.skip(info.project.name !== "phone", "the phone's short stage is the hard case");
  // ?cover= stands in for a drawer over the bottom of the stage, as the shell's inspector or results drawer
  await page.goto(`/?part=graph&theme=dark&nodes=300&edges=300&cover=560&interact=1`);
  await settled(page);
  const swatches = page.locator(".gu-legend .gu-swatch-button");
  expect(await swatches.count()).toBeGreaterThanOrEqual(8);
  const box = (selector: string) => page.locator(selector).evaluate((el) => el.getBoundingClientRect().toJSON() as DOMRect);
  const legend = await box(".gu-legend");
  const views = await box(".gu-view-switch");
  const stage = await box(".gu-graph");
  // Clear of the view switch, and inside the stage, so nothing of it is clipped
  expect(legend.top).toBeGreaterThanOrEqual(views.bottom);
  expect(legend.top).toBeGreaterThanOrEqual(stage.top);
  expect(legend.bottom).toBeLessThanOrEqual(stage.bottom - 560);
  // The zoom column, Box and Lasso select fit the uncovered stage too
  for (const control of [".gu-zoom", ".gu-box-toggle", ".gu-lasso-toggle"]) {
    const at = await box(control);
    expect(at.top, control).toBeGreaterThanOrEqual(views.bottom);
    expect(at.bottom, control).toBeLessThanOrEqual(stage.bottom - 560);
  }
  for (let i = 0; i < (await swatches.count()); i++) {
    const swatch = await swatches.nth(i).evaluate((el) => {
      el.scrollIntoView({ block: "nearest" });
      return el.getBoundingClientRect().toJSON() as DOMRect;
    });
    const shown = await box(".gu-legend");
    expect(swatch.top).toBeGreaterThanOrEqual(shown.top);
    expect(swatch.bottom).toBeLessThanOrEqual(shown.bottom);
  }
});

// Landscape (844 wide) and narrow (240 wide, where the legend's 150px minimum reaches Box select moved beside the zoom
// column, and the view switch scrolls within the room left of the zoom column): the phone layout, a stage under 330px
for (const width of [844, 240]) {
  test(`on a short phone stage ${width}px wide with the inspector drawer open, the zoom column and Box select stay in the stage above it, clear of the legend`, async ({
    page,
  }, info) => {
    test.skip(info.project.name !== "phone", "the phone layout");
    await page.setViewportSize({ width, height: 360 });
    const url = "/?part=graph&theme=dark&interact=1";
    await page.goto(url);
    await settled(page);
    const box = (selector: string) => page.locator(selector).evaluate((el) => el.getBoundingClientRect().toJSON() as DOMRect);
    const { height } = await box(".gu-graph");
    expect(height).toBeLessThan(330);
    // The inspector drawer's height on a phone: min(320px, 58%)
    const cover = Math.round(Math.min(320, height * 0.58));
    await page.goto(`${url}&cover=${cover}`);
    await settled(page);
    const stage = await box(".gu-graph");
    const views = await box(".gu-view-switch");
    const legend = await box(".gu-legend");
    const overlaps = (a: DOMRect, b: DOMRect) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
    const zoom = await box(".gu-zoom");
    const toggle = await box(".gu-box-toggle");
    const lasso = await box(".gu-lasso-toggle");
    for (const [name, at] of [
      ["zoom", zoom],
      ["Box select", toggle],
      ["Lasso select", lasso],
    ] as const) {
      expect(at.top, name).toBeGreaterThanOrEqual(stage.top);
      expect(at.bottom, name).toBeLessThanOrEqual(stage.bottom - cover);
      expect(overlaps(at, views), name).toBe(false);
      expect(overlaps(at, legend), name).toBe(false);
    }
    expect(overlaps(zoom, toggle)).toBe(false);
    expect(overlaps(zoom, lasso)).toBe(false);
    expect(overlaps(toggle, lasso)).toBe(false);
  });
}

test("hiding a category or restyling a label keeps the camera where the user put it", async ({ page }) => {
  await page.goto(legendPage("dark"));
  await settled(page);
  // The user pans and zooms away from the fit
  const camera = () =>
    page.evaluate(() => {
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const { x, y, ratio } = (window as any).__gu.sigma.getCamera().getState();
      return { x: Math.round(x * 1e4), y: Math.round(y * 1e4), ratio: Math.round(ratio * 1e4) };
    });
  await page.evaluate(() => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    (window as any).__gu.sigma.getCamera().setState({ x: 0.4, y: 0.6, ratio: 0.7 });
  });
  const moved = await camera();
  await page.getByRole("button", { name: "Hide Person" }).click();
  await expect(page.getByRole("button", { name: "Hide Person" })).toHaveAttribute("aria-pressed", "true");
  await page.waitForTimeout(600);
  expect(await camera()).toEqual(moved);
  // A style change: another colour for Paper
  await page.getByRole("list", { name: "Legend" }).getByRole("button", { name: "Change style of Paper" }).click();
  await page.getByRole("dialog").getByRole("radio", { name: "Colour 5" }).click();
  await page.keyboard.press("Escape");
  await page.waitForTimeout(600);
  expect(await camera()).toEqual(moved);
});

test("a folded legend is just its header row: no gap or band under it", async ({ page }) => {
  await page.goto(legendPage("dark", "&folded=1"));
  await settled(page);
  const sizes = await page.evaluate(() => {
    const legend = document.querySelector<HTMLElement>(".gu-legend")!;
    const header = legend.querySelector<HTMLElement>(".gu-legend-fold")!;
    const s = getComputedStyle(legend);
    const px = (v: string) => parseFloat(v) || 0;
    return {
      box: legend.getBoundingClientRect().height,
      expected: header.getBoundingClientRect().height + px(s.paddingTop) + px(s.paddingBottom) + px(s.borderTopWidth) + px(s.borderBottomWidth),
    };
  });
  expect(sizes.box).toBeCloseTo(sizes.expected, 1);
});
