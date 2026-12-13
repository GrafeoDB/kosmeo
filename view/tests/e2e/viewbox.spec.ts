import { expect, test, type Page } from "@playwright/test";

// ?sample=box: nodes given in a 620 by 400 viewBox, filling it to its corners (demo/graphs.ts, boxGraph)
const BOX = { width: 620, height: 400 };
// The corners the legend (bottom left), the tools (top right) and the zoom buttons (bottom right) would cover
const CORNERS = ["anton", "bea", "dev"];

/** Wait until the renderer is up, the layout done and the camera fitted and still. */
async function settled(page: Page) {
  await page.waitForFunction(() => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    return !!(window as any).__gu?.sigma && document.querySelector(".gu-graph")?.getAttribute("data-layout") === "done";
  });
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  await page.evaluate(() => (window as any).__gu.settled());
  await page.evaluate(() => document.fonts.ready);
}

for (const theme of ["dark", "light"] as const) {
  test(`a viewBox shows whole, its corner nodes and captions clear of the legend, the tools and the zoom buttons ${theme} screenshot`, async ({
    page,
  }, info) => {
    await page.goto(`/?part=graph&sample=box&legend=1&tools=1&theme=${theme}`);
    await settled(page);
    const found = await page.evaluate(
      ({ box, corners }) => {
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        const { graph, sigma } = (window as any).__gu;
        type Rect = { left: number; top: number; right: number; bottom: number };
        const stage = document.querySelector(".gu-graph-stage")!.getBoundingClientRect();
        const rel = (selector: string): Rect => {
          const r = document.querySelector(selector)!.getBoundingClientRect();
          return { left: r.left - stage.left, top: r.top - stage.top, right: r.right - stage.left, bottom: r.bottom - stage.top };
        };
        // The box's corners, as drawn and as Sigma frames it without the fit
        const rect = (camera?: object): Rect => {
          const a = sigma.graphToViewport({ x: 0, y: 0 }, camera && { cameraState: camera });
          const b = sigma.graphToViewport({ x: box.width, y: -box.height }, camera && { cameraState: camera });
          return { left: a.x, top: a.y, right: b.x, bottom: b.y };
        };
        const ctx = document.createElement("canvas").getContext("2d")!;
        const mono = getComputedStyle(document.documentElement).getPropertyValue("--gu-font-mono");
        const shapes = corners.map((id) => {
          const d = sigma.getNodeDisplayData(id);
          const { x, y, label } = graph.getNodeAttributes(id);
          const p = sigma.graphToViewport({ x, y });
          const r = sigma.scaleSize(d.size);
          ctx.font = `500 ${d.labelSize}px ${mono}`;
          // On the right, as a framed caption always is: a box larger than the text by its gap and a tenth
          const w = ctx.measureText(label).width * 1.1;
          const half = Math.max(r, d.labelSize / 2 + 4);
          // The text as drawn: 11 units high, never under 11 px, 3.25 units past the node
          const scale = (rect().right - rect().left) / box.width;
          ctx.font = `500 ${Math.max(11, 11 * scale)}px ${mono}`;
          const text = p.x + r + 3.25 * scale + ctx.measureText(label).width;
          return {
            id,
            text,
            node: { left: p.x - r, top: p.y - r, right: p.x + r, bottom: p.y + r },
            caption: { left: p.x + r, top: p.y - half, right: p.x + r + 12 + w, bottom: p.y + half },
          };
        });
        return {
          width: stage.width,
          height: stage.height,
          legend: rel(".gu-legend"),
          tools: rel(".gu-graph-tools"),
          zoom: rel(".gu-zoom"),
          shown: rect(),
          framed: rect({ x: 0.5, y: 0.5, ratio: 1, angle: 0 }),
          shapes,
        };
      },
      { box: BOX, corners: CORNERS },
    );
    type Rect = (typeof found)["legend"];
    const clear = (a: Rect, b: Rect) => a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top;
    // The whole box on the stage, its aspect kept
    expect(found.shown.left).toBeGreaterThanOrEqual(-0.5);
    expect(found.shown.top).toBeGreaterThanOrEqual(-0.5);
    expect(found.shown.right).toBeLessThanOrEqual(found.width + 0.5);
    expect(found.shown.bottom).toBeLessThanOrEqual(found.height + 0.5);
    expect((found.shown.right - found.shown.left) / (found.shown.bottom - found.shown.top)).toBeCloseTo(BOX.width / BOX.height, 2);
    // On a desktop the height limits the box, and Sigma's frame puts its corner under the legend: the fit moved it
    if (info.project.name === "desktop") expect(clear(found.framed, found.legend)).toBe(false);
    for (const { id, node, caption, text } of found.shapes) {
      expect(text, `${id}'s caption past the stage's right edge`).toBeLessThanOrEqual(found.width);
      for (const [name, float] of [
        ["legend", found.legend],
        ["tools", found.tools],
        ["zoom buttons", found.zoom],
      ] as const) {
        expect(clear(node, float), `${id}'s node under the ${name}`).toBe(true);
        expect(clear(caption, float), `${id}'s caption under the ${name}`).toBe(true);
      }
    }
    await page.mouse.move(5, 5);
    await expect(page).toHaveScreenshot(`viewbox-${theme}-${info.project.name}.png`);
  });
}

// The graph arriving after the view mounted (&arrive=1): its renderer starts with the graph, and a fit before Sigma's
// first frame for it once measured the box by a fresh Sigma's framing, drawing every node on one point. A race: each
// animation frame here comes 150 ms late, so the layout is done and fitted before Sigma's first frame, every time
test("a viewBox whose graph arrives after the view mounted draws every node apart and on the stage", async ({ page }) => {
  await page.addInitScript(() => {
    const frame = window.requestAnimationFrame.bind(window);
    window.requestAnimationFrame = (callback) => frame(() => setTimeout(() => callback(performance.now()), 150));
  });
  for (let i = 0; i < 3; i++) {
    await page.goto(`/?part=graph&sample=box&legend=1&tools=1&arrive=1`);
    await settled(page);
    const found = await page.evaluate(() => {
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const { graph, sigma } = (window as any).__gu;
      const stage = document.querySelector(".gu-graph-stage")!.getBoundingClientRect();
      const at = graph.mapNodes((_id: string, a: { x: number; y: number }) => sigma.graphToViewport({ x: a.x, y: a.y }));
      return { width: stage.width, height: stage.height, at: at as { x: number; y: number }[], ratio: sigma.getCamera().getState().ratio as number };
    });
    expect(found.at).toHaveLength(6);
    expect(found.ratio).toBeLessThan(2);
    for (const p of found.at) {
      expect(p.x).toBeGreaterThanOrEqual(0);
      expect(p.y).toBeGreaterThanOrEqual(0);
      expect(p.x).toBeLessThanOrEqual(found.width);
      expect(p.y).toBeLessThanOrEqual(found.height);
    }
    // Apart: the nearest two of the box's nodes are far more than a node's size from each other
    const nearest = Math.min(...found.at.flatMap((a, i) => found.at.slice(i + 1).map((b) => Math.hypot(a.x - b.x, a.y - b.y))));
    expect(nearest).toBeGreaterThan(40);
  }
});
