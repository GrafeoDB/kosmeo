import { expect, test, type Page } from "@playwright/test";
import path from "node:path";
import { research } from "../fixtures/research.js";

const HUB_STATUS = `Ines Moreau, Person, 1 of ${research.nodes.length}`;

// Relationships within reach: picked in the graph by a click, a tap or the keyboard cursor, and shown in their own card;
// and room for every caption in the fitted camera. The fixture's hub p01 ("Ines Moreau") is the first node, and its
// first relationship, e0, runs to w01

async function settled(page: Page) {
  await page.waitForFunction(
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    () => !!(window as any).__gu?.sigma && document.querySelector(".gu-graph")?.getAttribute("data-layout") === "done",
  );
  // The camera fitted and still: a kosmeo layout is done before the fit after it has run
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  await page.evaluate(() => (window as any).__gu.settled());
  await page.evaluate(() => document.fonts.ready);
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
}

/** A relationship whose middle, and the stage within `reach` px of it, has no node; with its middle and direction in window pixels. */
async function lonelyEdge(page: Page, reach: number) {
  return page.evaluate((reach) => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const { graph, sigma } = (window as any).__gu;
    const stage = document.querySelector(".gu-graph-stage")!.getBoundingClientRect();
    const at = (id: string) => sigma.graphToViewport({ x: graph.getNodeAttribute(id, "x"), y: graph.getNodeAttribute(id, "y") });
    const nodes = graph.nodes().map((id: string) => ({ id, p: at(id) }));
    let best: { id: string; x: number; y: number; nx: number; ny: number } | null = null;
    graph.forEachEdge((id: string, _a: unknown, source: string, target: string) => {
      if (best || source === target || graph.edges(source, target).length > 1) return;
      const a = at(source);
      const b = at(target);
      const length = Math.hypot(b.x - a.x, b.y - a.y);
      if (length < 60) return;
      const mid = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
      if (mid.x < 40 || mid.y < 40 || mid.x > stage.width - 40 || mid.y > stage.height - 40) return;
      // No other node, and no other relationship, near the middle
      if (nodes.some((n: { p: { x: number; y: number } }) => Math.hypot(n.p.x - mid.x, n.p.y - mid.y) < reach + 14)) return;
      let crowded = false;
      graph.forEachEdge((other: string, _b: unknown, s: string, t: string) => {
        if (other === id || crowded) return;
        const p = at(s);
        const q = at(t);
        const dx = q.x - p.x;
        const dy = q.y - p.y;
        const k = Math.max(0, Math.min(1, ((mid.x - p.x) * dx + (mid.y - p.y) * dy) / (dx * dx + dy * dy || 1)));
        if (Math.hypot(p.x + k * dx - mid.x, p.y + k * dy - mid.y) < reach + 6) crowded = true;
      });
      if (crowded) return;
      best = { id, x: stage.left + mid.x, y: stage.top + mid.y, nx: -(b.y - a.y) / length, ny: (b.x - a.x) / length };
    });
    return best as { id: string; x: number; y: number; nx: number; ny: number } | null;
  }, reach);
}

// eslint-disable-next-line @typescript-eslint/no-explicit-any
const selected = (page: Page) => page.evaluate(() => (window as any).__gu?.selected ?? null);

test.describe("relationships in the graph", () => {
  test("a click on a relationship selects it; a node over it wins; the empty stage clears", async ({ page }, info) => {
    test.skip(info.project.name !== "desktop", "a mouse");
    await page.goto("/?part=graph&nodes=8&edges=6");
    await settled(page);
    const edge = await lonelyEdge(page, 24);
    expect(edge).not.toBeNull();
    // Sigma takes two clicks within its 300 ms as a double click: each click here waits that out first
    const click = async (x: number, y: number) => {
      await page.waitForTimeout(400);
      await page.mouse.click(x, y);
    };
    await click(edge!.x, edge!.y);
    await expect.poll(() => selected(page)).toBe(edge!.id);
    // 20px off is the stage
    await click(edge!.x + 20 * edge!.nx, edge!.y + 20 * edge!.ny);
    await expect.poll(() => selected(page)).toBeNull();
    // 11px off the hairline is still the relationship: 13px on each side, for a mouse too
    await click(edge!.x + 11 * edge!.nx, edge!.y + 11 * edge!.ny);
    await expect.poll(() => selected(page)).toBe(edge!.id);
    // A node's middle takes the click, though relationships run under it
    const node = await page.evaluate(() => {
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const { graph, sigma } = (window as any).__gu;
      const stage = document.querySelector(".gu-graph-stage")!.getBoundingClientRect();
      const id = graph.nodes().reduce((a: string, b: string) => (graph.degree(b) > graph.degree(a) ? b : a));
      const p = sigma.graphToViewport({ x: graph.getNodeAttribute(id, "x"), y: graph.getNodeAttribute(id, "y") });
      return { id, x: stage.left + p.x, y: stage.top + p.y };
    });
    await click(node.x, node.y);
    await expect.poll(() => selected(page)).toBe(node.id);
  });
});

test.describe("relationships on a touch screen", () => {
  test.use({ hasTouch: true });

  test("a tap 12px beside a hairline still picks it (a target over 24px)", async ({ page }) => {
    await page.goto("/?part=graph&nodes=8&edges=6");
    await settled(page);
    const edge = await lonelyEdge(page, 20);
    expect(edge).not.toBeNull();
    await page.touchscreen.tap(edge!.x + 12 * edge!.nx, edge!.y + 12 * edge!.ny);
    await expect.poll(() => selected(page)).toBe(edge!.id);
  });

  test("the keyboard cursor steps from a node to its relationships, reads them, selects one and goes back", async ({ page }) => {
    await page.goto("/?part=graph");
    await settled(page);
    const canvas = page.getByRole("group", { name: "Graph canvas" });
    await canvas.focus();
    await page.keyboard.press("Home");
    const status = page.getByRole("status", { name: "Graph cursor" });
    await expect(status).toHaveText(HUB_STATUS);
    await page.keyboard.press("r");
    await expect(status).toHaveText(/^AUTHORED, Ines Moreau to Stress layouts for large graphs, relationship 1 of \d+$/);
    await page.keyboard.press("Enter");
    await expect.poll(() => selected(page)).toBe("e0");
    await page.keyboard.press("Shift+R");
    await expect(status).toHaveText(/, relationship (\d+) of \1$/);
    await page.keyboard.press("Escape");
    await expect(status).toHaveText(HUB_STATUS);
  });
});

test.describe("details cards", () => {
  test("a relationship's card is named by its type, says both ends in words, focuses itself and gives focus back", async ({ page }) => {
    await page.goto("/?part=details");
    const card = page.getByRole("dialog", { name: "AUTHORED" });
    await expect(card).toBeFocused();
    await expect(card.getByText("from Ines Moreau to Stress layouts for large graphs")).toBeVisible();
    await expect(card.getByText("_internal")).toHaveCount(0);
    // Opened with focus nowhere, it gives focus to the graph
    await page.keyboard.press("Escape");
    await expect(card).toHaveCount(0);
    await expect(page.getByRole("group", { name: "Graph canvas" })).toBeFocused();
    // Opened from a button, it gives focus back there
    const open = page.getByRole("button", { name: "Open the card" });
    await open.focus();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("dialog", { name: "AUTHORED" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(open).toBeFocused();
  });

  for (const theme of ["dark", "light"] as const) {
    test(`relationship card ${theme} screenshot`, async ({ page }, info) => {
      await page.goto(`/?part=details&theme=${theme}${info.project.name === "phone" ? "&sheet=1" : ""}`);
      await expect(page.getByRole("dialog", { name: "AUTHORED" })).toBeFocused();
      await page.evaluate(() => document.fonts.ready);
      await page.mouse.move(5, 5);
      await expect(page).toHaveScreenshot(`relationship-card-${theme}-${info.project.name}.png`);
    });

    test(`a node's details in the sheet, long keys kept whole ${theme} screenshot`, async ({ page }, info) => {
      await page.goto(`/?part=details&node=1&sheet=1&theme=${theme}`);
      const sheet = page.getByRole("dialog", { name: "Ines Moreau" });
      await expect(sheet).toBeFocused();
      const key = sheet.getByText("a_longer_property_key");
      await expect(key).toHaveAttribute("title", "a_longer_property_key");
      expect(await key.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
      await page.evaluate(() => document.fonts.ready);
      await page.mouse.move(5, 5);
      await expect(page).toHaveScreenshot(`details-sheet-${theme}-${info.project.name}.png`);
    });
  }
});

/** Each node's caption: its text, whether it is drawn, and whether it lies inside the stage above the drawer. */
async function captions(page: Page, cover: number) {
  return page.evaluate((cover) => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const { graph, sigma } = (window as any).__gu;
    const stage = document.querySelector<HTMLElement>(".gu-graph-stage")!;
    const ctx = document.createElement("canvas").getContext("2d")!;
    // The home look draws captions in the body family at 400
    ctx.font = `400 11px ${getComputedStyle(stage).getPropertyValue("--gu-font-body")}`;
    const out: { label: string; drawn: boolean; inside: boolean }[] = [];
    graph.forEachNode((id: string, attrs: { x: number; y: number; label?: string }) => {
      const state = sigma.getNodeState(id);
      if (!attrs.label || state.isHidden) return;
      const p = sigma.graphToViewport({ x: attrs.x, y: attrs.y });
      const r = sigma.scaleSize(sigma.getNodeDisplayData(id).size);
      const text = ctx.measureText(attrs.label).width;
      const w = 6 + text;
      // Beside the node at mid-height, or above or below it, centred
      const side = state.labelSide;
      const [left, right] =
        side === "above" || side === "below" ? [p.x - text / 2, p.x + text / 2] : side === "left" ? [p.x - r - w, p.x] : [p.x, p.x + r + w];
      const [top, bottom] = side === "above" ? [p.y - r - 6 - 14, p.y] : side === "below" ? [p.y, p.y + r + 6 + 14] : [p.y - 7, p.y + 7];
      // Clear of the stage's edges by 2px at least: a caption that ends on the edge has its last glyph cut
      const inside = left >= 2 && right <= stage.clientWidth - 2 && top >= 0 && bottom <= stage.clientHeight - cover;
      out.push({ label: attrs.label, drawn: state.labelSide !== "none", inside });
    });
    return out;
  }, cover);
}

test("every caption of the 11-node star is drawn and inside the stage, above a drawer", async ({ page }, info) => {
  // A phone above the folded results drawer (its 33px header), and a desktop above an open one
  const [width, height, cover] = info.project.name === "phone" ? [390, 844, 33] : [1200, 700, 240];
  await page.setViewportSize({ width, height });
  // With the tools float at the top
  await page.goto(`/?part=graph&sample=star&home=1&legend=1&tools=1&cover=${cover}`);
  await settled(page);
  const all = await captions(page, cover);
  expect(all).toHaveLength(11);
  expect(
    all.filter((c) => !c.drawn).map((c) => c.label),
    "hidden",
  ).toEqual([]);
  expect(
    all.filter((c) => !c.inside).map((c) => c.label),
    "cut",
  ).toEqual([]);
});

test("a caption drawn is never cut by the stage's edge or a drawer, on the fixture too", async ({ page }, info) => {
  const [width, height, cover] = info.project.name === "phone" ? [390, 844, 320] : [1200, 700, 240];
  await page.setViewportSize({ width, height });
  await page.goto(`/?part=graph&legend=1&home=1&cover=${cover}`);
  await settled(page);
  const all = await captions(page, cover);
  expect(
    all.filter((c) => c.drawn && !c.inside).map((c) => c.label),
    "cut",
  ).toEqual([]);
});

test("on a short stage the graph keeps at least 85% of the size it has without captions", async ({ page }, info) => {
  // The package's own fit, served by the demo's dev server, fits the same nodes, floats and drawer without captions
  const fit = `/@fs/${path.resolve("src/graph/fit.ts").split(path.sep).join("/")}`;
  const cases = [["/?part=graph&legend=1&cover=250", info.project.name === "phone" ? 390 : 900, 400]];
  for (const [url, width, height] of cases as [string, number, number][]) {
    await page.setViewportSize({ width, height });
    await page.goto(url);
    await settled(page);
    const { ratio, bare, span } = await page.evaluate(async (fit) => {
      const { fitCamera } = await import(/* @vite-ignore */ fit);
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const { graph, sigma } = (window as any).__gu;
      const root = document.querySelector<HTMLElement>(".gu-graph")!;
      const stage = document.querySelector<HTMLElement>(".gu-graph-stage")!.getBoundingClientRect();
      const cover = parseFloat(root.style.getPropertyValue("--gu-graph-cover")) || 0;
      const float = (selector: string, edge: string, side: string) => {
        const b = root.querySelector(selector)?.getBoundingClientRect();
        return b && b.width > 0
          ? [{ left: b.left - stage.left, top: b.top - stage.top, right: b.right - stage.left, bottom: b.bottom - stage.top, edge, side }]
          : [];
      };
      const nodes: { x: number; y: number; size: number }[] = [];
      graph.forEachNode((id: string) => {
        const d = sigma.getNodeDisplayData(id);
        if (d) nodes.push({ x: d.x, y: d.y, size: d.size });
      });
      const bare = fitCamera(
        {
          width: stage.width,
          height: stage.height,
          cover,
          nodes,
          framedToViewport: (p: unknown, c: unknown) => sigma.framedGraphToViewport(p, { cameraState: c }),
          viewportToFramed: (p: unknown, c: unknown) => sigma.viewportToFramedGraph(p, { cameraState: c }),
        },
        [...float(".gu-legend", "bottom", "left"), ...float(".gu-graph-tools", "top", "right")],
      );
      // How much of what shows above the drawer the drawn nodes span, across or down
      const xs: number[] = [];
      const ys: number[] = [];
      graph.forEachNode((_id: string, a: { x: number; y: number }) => {
        const v = sigma.graphToViewport({ x: a.x, y: a.y });
        xs.push(v.x);
        ys.push(v.y);
      });
      const span = Math.max((Math.max(...xs) - Math.min(...xs)) / stage.width, (Math.max(...ys) - Math.min(...ys)) / (stage.height - cover));
      return { ratio: sigma.getCamera().getState().ratio, bare: bare.ratio, span };
    }, fit);
    expect(ratio, url).toBeLessThanOrEqual(bare / 0.85 + 1e-6);
    // Never a dot: the graph spans at least half of the visible stage one way
    expect(span, url).toBeGreaterThanOrEqual(0.5);
  }
});
