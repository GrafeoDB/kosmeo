import { expect, test, type Page } from "@playwright/test";

// The app's floats over the graph: tools (top right, under the view switch on a stage up to 600px wide) and the note
// (top centre, under the view switch); the legend's floor on a short stage

/** Wait until the density has measured: the 3D view's drawing() the same over two reads half a second apart. */
async function drawingStill(page: Page) {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const read = () => page.evaluate(() => JSON.stringify((window as any).__gu.three.drawing()));
  await expect
    .poll(
      async () => {
        const before = await read();
        await page.waitForTimeout(500);
        return before === (await read());
      },
      { timeout: 10_000 },
    )
    .toBe(true);
}

async function settled(page: Page, selector = ".gu-graph", ready = "sigma") {
  await page.waitForFunction(
    ([sel, key]) =>
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      !!(window as any).__gu?.[key] && document.querySelector(sel)?.getAttribute("data-layout") === "done",
    [selector, ready] as const,
  );
  if (ready === "sigma") {
    // The camera fitted and still and the density's pass drawn: the fit after a kosmeo layout can still be easing once
    // the layout is done, and the density redraws a moment after the last frame
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    await page.evaluate(() => (window as any).__gu.settled());
  }
  await page.evaluate(() => document.fonts.ready);
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
}

const box = (page: Page, selector: string) =>
  page
    .locator(selector)
    .first()
    .evaluate((el) => el.getBoundingClientRect().toJSON() as DOMRect);
const overlaps = (a: DOMRect, b: DOMRect) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;

test("tools sit top right on a wide stage, under the view switch on a narrow one; the note under the switch, centred", async ({ page }) => {
  for (const width of [1200, 560]) {
    await page.setViewportSize({ width, height: 700 });
    await page.goto("/?part=graph&theme=dark&tools=1&note=Click%20a%20node%20to%20connect%20to.");
    await settled(page);
    const stage = await box(page, ".gu-graph");
    const tools = await box(page, ".gu-graph-tools");
    const views = await box(page, ".gu-view-switch");
    const note = await box(page, ".gu-graph-note");
    expect(Math.abs(stage.right - 12 - tools.right), `${width} right`).toBeLessThanOrEqual(1);
    if (stage.width > 600) expect(Math.abs(tools.top - stage.top - 12), `${width} top`).toBeLessThanOrEqual(1);
    else expect(tools.top, `${width} under the switch`).toBeGreaterThanOrEqual(views.bottom);
    expect(overlaps(tools, views), `${width} clear of the switch`).toBe(false);
    expect(note.top, `${width} note under the switch`).toBeGreaterThanOrEqual(views.bottom);
    expect(overlaps(note, tools), `${width} note clear of the tools`).toBe(false);
    expect(Math.abs((note.left + note.right) / 2 - (stage.left + stage.right) / 2), `${width} note centred`).toBeLessThanOrEqual(1);
    await expect(page.getByRole("status").filter({ hasText: "Click a node to connect to." })).toBeVisible();
  }
});

/** Each node's box on screen that is outside the stage or under the switch, the tools, the note or the legend. */
const covered = (page: Page) =>
  page.evaluate(() => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const { graph, sigma } = (window as any).__gu;
    const stage = document.querySelector<HTMLElement>(".gu-graph-stage")!.getBoundingClientRect();
    const floats = [...document.querySelectorAll<HTMLElement>(".gu-view-switch, .gu-graph-tools, .gu-graph-note > .gu-float, .gu-legend")]
      .map((el) => el.getBoundingClientRect())
      .filter((b) => b.width > 0);
    const hits: string[] = [];
    graph.forEachNode((id: string) => {
      const data = sigma.getNodeDisplayData(id);
      if (!data || data.hidden) return;
      const p = sigma.framedGraphToViewport(data);
      const r = sigma.scaleSize(data.size);
      const b = { left: stage.left + p.x - r, top: stage.top + p.y - r, right: stage.left + p.x + r, bottom: stage.top + p.y + r };
      const out = b.left < stage.left || b.top < stage.top || b.right > stage.right || b.bottom > stage.bottom;
      const under = floats.some((f) => b.left < f.right && f.left < b.right && b.top < f.bottom && f.top < b.bottom);
      if (out || under) hits.push(id);
    });
    return hits;
  });

// A lit result: the note's text, the switch and the tools along the top, the legend at the bottom left
test("the fit, the first one and Fit to view, keeps every node clear of the switch, the tools, the note and the legend", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  for (const graph of ["", "&nodes=300&edges=600"]) {
    const note = "The query matched 20 of 64 nodes and 25 of 152 relationships; the legend counts the whole graph.";
    await page.goto(`/?part=graph&theme=dark&tools=1&legend=1${graph}&note=${encodeURIComponent(note)}`);
    await settled(page);
    expect(await covered(page), `${graph || "fixture"}: first fit`).toEqual([]);
    await page.getByRole("button", { name: "Zoom in" }).click();
    await page.getByRole("button", { name: "Fit to view" }).click();
    await expect.poll(() => covered(page), { message: `${graph || "fixture"}: Fit to view` }).toEqual([]);
  }
});

test("on a narrow stage under a drawer, a full legend, the tools, the note, the switch and the zoom column never overlap", async ({ page }) => {
  for (const height of [844, 600]) {
    await page.setViewportSize({ width: 390, height });
    // Ten labels: a legend taller than the room left
    await page.goto("/?part=graph&theme=dark&nodes=300&edges=600&legend=1&cover=250&tools=1&note=Click%20a%20node%20to%20connect%20to.");
    await settled(page);
    const floats = await page.evaluate(() =>
      [".gu-legend", ".gu-graph-tools", ".gu-graph-note > .gu-float", ".gu-view-switch", ".gu-zoom", ".gu-box-toggle", ".gu-lasso-toggle"]
        .map((s) => [s, document.querySelector(s)?.getBoundingClientRect().toJSON() as DOMRect | undefined] as const)
        .filter(([, b]) => b !== undefined && b.width > 0),
    );
    expect(floats.map(([s]) => s)).toEqual(expect.arrayContaining([".gu-legend", ".gu-graph-tools", ".gu-graph-note > .gu-float", ".gu-zoom"]));
    for (const [i, [a, boxA]] of floats.entries()) {
      for (const [b, boxB] of floats.slice(i + 1)) expect(overlaps(boxA!, boxB!), `${height}: ${a} and ${b}`).toBe(false);
    }
  }
});

for (const theme of ["dark", "light"] as const) {
  test(`graph with tools and a note, narrow ${theme} screenshot`, async ({ page }, info) => {
    if (info.project.name === "desktop") await page.setViewportSize({ width: 560, height: 700 });
    await page.goto(`/?part=graph&theme=${theme}&tools=1&note=Click%20a%20node%20to%20connect%20to.`);
    await settled(page);
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`graph-floats-${theme}-${info.project.name}.png`);
  });

  test(`3D with the Edges and Labels switches ${theme} screenshot`, async ({ page }, info) => {
    await page.goto(`/?part=graph3d&theme=${theme}&toggles=1`);
    await settled(page, ".gu-graph3d", "three");
    const edges = page.getByRole("button", { name: "Edges" });
    await expect(edges).toHaveAttribute("aria-pressed", "true");
    await edges.click();
    await expect(edges).toHaveAttribute("aria-pressed", "false");
    await page.getByRole("button", { name: "Labels" }).click();
    await expect(page.locator(".gu-graph3d-labels span").first()).toBeHidden();
    await page.mouse.move(0, 0);
    await drawingStill(page);
    await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
    await expect(page.locator(".gu-graph3d")).toHaveScreenshot(`graph3d-switches-${theme}-${info.project.name}.png`);
  });

  test(`legend on a short stage under a drawer keeps a row ${theme} screenshot`, async ({ page }, info) => {
    await page.setViewportSize({ width: info.project.name === "phone" ? 390 : 900, height: 400 });
    await page.goto(`/?part=graph&theme=${theme}&legend=1&cover=250`);
    await settled(page);
    const legend = await box(page, ".gu-legend");
    // Its first row: the fold header the legend has with hide toggles
    const row = await box(page, ".gu-legend-fold");
    expect(legend.height).toBeGreaterThanOrEqual(39);
    expect(row.top).toBeGreaterThanOrEqual(legend.top);
    expect(row.bottom).toBeLessThanOrEqual(legend.bottom);
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`legend-short-${theme}-${info.project.name}.png`);
  });
}
