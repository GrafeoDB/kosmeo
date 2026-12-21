import { expect, test, type Page } from "@playwright/test";

// ?interact=1 wires the graph's interaction props to window.__gu.events; these tests read it through evaluate. The
// nodes are the fixture's roles (tests/fixtures/research.ts): the hub p01 ("Ines Moreau"), j02 not next to it, the
// drag node p08 with its neighbour w07 and, four or more hops away, p16 and p17; Lab is the type a 2.5D view lowers
type Event = { type: string; [key: string]: unknown };
type Point = { x: number; y: number };

const graphPage = (theme: string, params = "") => `/?part=graph&theme=${theme}&interact=1${params}`;

/** Wait until the renderer is up, the layout has stopped and the camera is fitted and still, with the last positions drawn. */
async function settled(page: Page) {
  await page.waitForFunction(() => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    return !!(window as any).__gu?.sigma && document.querySelector(".gu-graph")?.getAttribute("data-layout") === "done";
  });
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  await page.evaluate(() => (window as any).__gu.settled());
  await page.evaluate(() => document.fonts.ready);
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
}

/** Where a node is drawn, in page pixels. */
function nodeAt(page: Page, id: string): Promise<Point> {
  return page.evaluate((id) => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const { graph, sigma } = (window as any).__gu;
    const p = sigma.graphToViewport({ x: graph.getNodeAttribute(id, "x"), y: graph.getNodeAttribute(id, "y") });
    const box = sigma.getContainer().getBoundingClientRect();
    return { x: box.left + p.x, y: box.top + p.y };
  }, id);
}

function events(page: Page): Promise<Event[]> {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  return page.evaluate(() => (window as any).__gu.events ?? []);
}

const ofType = async (page: Page, type: string) => (await events(page)).filter((e) => e.type === type);

/** Tab from the top of the page until the graph canvas has focus. */
async function tabToGraph(page: Page) {
  const canvas = page.getByRole("group", { name: "Graph canvas" });
  for (let i = 0; i < 30 && !(await canvas.evaluate((el) => el === document.activeElement)); i++) await page.keyboard.press("Tab");
  await expect(canvas).toBeFocused();
}

/** A query field in the page's header, beside the graph, as an app's editor: focused, empty. */
async function queryField(page: Page) {
  await page.evaluate(() => {
    const field = Object.assign(document.createElement("textarea"), { rows: 1 });
    field.setAttribute("aria-label", "Query");
    field.style.height = "24px";
    document.querySelector(".demo-top")!.append(field);
  });
  const query = page.getByRole("textbox", { name: "Query" });
  await query.focus();
  return query;
}

/**
 * A rectangle around three nearby nodes and no other, starting and ending on the bare stage, in page pixels, and a
 * node outside it, clear of the floating controls, to click.
 */
function boxPlan(page: Page) {
  return page.evaluate(() => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const { graph, sigma } = (window as any).__gu;
    const stage = sigma.getContainer().getBoundingClientRect();
    const floats = [...document.querySelectorAll(".gu-float")].map((el) => el.getBoundingClientRect());
    const nodes = graph.nodes().map((id: string) => {
      const p = sigma.graphToViewport({ x: graph.getNodeAttribute(id, "x"), y: graph.getNodeAttribute(id, "y") });
      return { id, x: stage.left + p.x, y: stage.top + p.y, r: sigma.scaleSize(sigma.getNodeDisplayData(id).size) };
    });
    const bare = (x: number, y: number) =>
      x > stage.left &&
      x < stage.right &&
      y > stage.top &&
      y < stage.bottom &&
      nodes.every((n: { x: number; y: number; r: number }) => Math.hypot(n.x - x, n.y - y) > n.r + 4) &&
      floats.every((f) => x < f.left || x > f.right || y < f.top || y > f.bottom);
    for (const n of nodes) {
      const three = [...nodes].sort((a, b) => Math.hypot(a.x - n.x, a.y - n.y) - Math.hypot(b.x - n.x, b.y - n.y)).slice(0, 3);
      const pad = 6;
      const x0 = Math.min(...three.map((t) => t.x)) - pad;
      const y0 = Math.min(...three.map((t) => t.y)) - pad;
      const x1 = Math.max(...three.map((t) => t.x)) + pad;
      const y1 = Math.max(...three.map((t) => t.y)) + pad;
      const inside = nodes.filter((o: { x: number; y: number }) => o.x >= x0 && o.x <= x1 && o.y >= y0 && o.y <= y1);
      const away = nodes.find(
        (o: { x: number; y: number }) => !inside.includes(o) && floats.every((f) => o.x < f.left || o.x > f.right || o.y < f.top || o.y > f.bottom),
      );
      if (inside.length === 3 && bare(x0, y0) && bare(x1, y1) && away) {
        return { x0, y0, x1, y1, ids: three.map((t) => t.id).sort(), away: { id: away.id as string, x: away.x as number, y: away.y as number } };
      }
    }
    return null;
  });
}

type Box = { x: number; y: number; width: number; height: number };

/** The floating controls over the graph, in page pixels: the legend, zoom, Box and Lasso select and the view switch. */
async function overlays(page: Page): Promise<Box[]> {
  const controls = [
    page.getByRole("list", { name: "Legend" }),
    page.getByRole("group", { name: "Zoom" }),
    page.getByRole("button", { name: "Box select" }),
    page.getByRole("button", { name: "Lasso select" }),
    page.getByRole("radiogroup", { name: "View" }),
  ];
  const boxes = await Promise.all(controls.map(async (c) => ((await c.count()) > 0 ? c.first().boundingBox() : null)));
  return boxes.filter((b): b is Box => b !== null);
}

/**
 * Whether a node is in view as the cursor pan means it (the rule of revealTarget): wholly inside the stage and 8px
 * clear of every floating control; under the given camera, or the current one. Also the camera now.
 */
async function placeOf(page: Page, id: string, camera?: object) {
  const boxes = await overlays(page);
  return page.evaluate(
    ({ id, boxes, camera }) => {
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const { sigma } = (window as any).__gu;
      const d = sigma.getNodeDisplayData(id);
      const p = sigma.framedGraphToViewport({ x: d.x, y: d.y }, camera ? { cameraState: camera } : {});
      const stage = sigma.getContainer().getBoundingClientRect();
      const [x, y, r, gap] = [stage.left + p.x, stage.top + p.y, d.size, 8];
      const under = (b: { x: number; y: number; width: number; height: number }) =>
        x + r + gap > b.x && x - r - gap < b.x + b.width && y + r + gap > b.y && y - r - gap < b.y + b.height;
      return {
        inside: p.x - r >= 0 && p.x + r <= stage.width && p.y - r >= 0 && p.y + r <= stage.height,
        underControl: boxes.some(under),
        camera: sigma.getCamera().getState() as { x: number; y: number; ratio: number },
      };
    },
    { id, boxes, camera },
  );
}

/** Zoom in on a node (ratio 0.1), so most of the graph is off screen, and count the camera's updates from here. */
async function zoomOnto(page: Page, id: string) {
  await page.evaluate((id) => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const { sigma } = (window as any).__gu;
    const d = sigma.getNodeDisplayData(id);
    const camera = sigma.getCamera();
    camera.setState({ x: d.x, y: d.y, ratio: 0.1, angle: 0 });
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    (window as any).__cameraUpdates = 0;
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    camera.on("updated", () => (window as any).__cameraUpdates++);
  }, id);
}

// eslint-disable-next-line @typescript-eslint/no-explicit-any
const cameraUpdates = (page: Page) => page.evaluate(() => (window as any).__cameraUpdates as number);

/**
 * Arrow keys from the cursor (on a visible node) until one reaches a node that was off screen; returns that node and
 * how many camera updates the key that reached it caused, once the camera has stopped.
 */
async function arrowToOffScreen(page: Page): Promise<{ id: string; updates: number }> {
  for (let i = 0; i < 16; i++) {
    const key = ["ArrowRight", "ArrowDown", "ArrowLeft", "ArrowUp"][Math.floor(i / 4)];
    const before = await cameraUpdates(page);
    const camera = (await placeOf(page, (await cursorNode(page))!)).camera;
    await page.keyboard.press(key);
    const id = (await cursorNode(page))!;
    // Where the new node was under the camera before the key
    const was = await placeOf(page, id, camera);
    if (was.inside && !was.underControl) {
      // A node already in view: the camera stays
      expect(await cameraUpdates(page)).toBe(before);
      continue;
    }
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    await expect.poll(() => page.evaluate(() => (window as any).__gu.sigma.getCamera().isAnimating())).toBe(false);
    await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
    return { id, updates: (await cameraUpdates(page)) - before };
  }
  throw new Error("no arrow reached a node off screen");
}

/** The node under the keyboard cursor, read from the renderer's node state. */
function cursorNode(page: Page): Promise<string | null> {
  return page.evaluate(() => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const { graph, sigma } = (window as any).__gu;
    return graph.nodes().find((n: string) => sigma.getNodeState(n).isCursor) ?? null;
  });
}

for (const theme of ["dark", "light"] as const) {
  test(`graph keyboard cursor ${theme} screenshot`, async ({ page }, info) => {
    await page.goto(graphPage(theme));
    await settled(page);
    await tabToGraph(page);
    await page.keyboard.press("ArrowRight");
    await expect.poll(() => cursorNode(page)).not.toBeNull();
    await expect(page).toHaveScreenshot(`graph-keyboard-cursor-${theme}-${info.project.name}.png`);
  });

  test(`graph box select ${theme} screenshot`, async ({ page }, info) => {
    await page.goto(graphPage(theme));
    await settled(page);
    await page.getByRole("button", { name: "Box select" }).click();
    // Off the toggle, so the shot shows it pressed, not hovered
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`graph-box-select-${theme}-${info.project.name}.png`);
  });

  test(`graph lasso ${theme} screenshot`, async ({ page }, info) => {
    test.skip(info.project.name !== "desktop", "the path goes round three nodes boxPlan finds on the desktop stage");
    await page.goto(graphPage(theme));
    await settled(page);
    const plan = (await boxPlan(page))!;
    await page.getByRole("button", { name: "Lasso select" }).click();
    await page.mouse.move(plan.x0, plan.y0);
    await page.mouse.down();
    for (const [x, y] of [
      [plan.x1, plan.y0],
      [plan.x1 + 24, (plan.y0 + plan.y1) / 2],
      [plan.x1, plan.y1],
      [plan.x0, plan.y1],
    ])
      await page.mouse.move(x, y, { steps: 6 });
    await expect(page.locator(".gu-graph-lasso polygon")).toBeVisible();
    await expect(page).toHaveScreenshot(`graph-lasso-${theme}-${info.project.name}.png`);
    await page.mouse.up();
  });

  test(`graph search frame ${theme} screenshot`, async ({ page }, info) => {
    // One match: the camera zooms in on it, as far as a frame goes
    await page.goto(graphPage(theme, "&highlight=Moreau"));
    await settled(page);
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`graph-search-frame-${theme}-${info.project.name}.png`);
  });

  test.describe(`graph interaction ${theme}`, () => {
    test.skip(({ viewport }) => (viewport?.width ?? 0) < 900, "desktop only");

    test("a right-click on a node reports it to onContextMenu", async ({ page }) => {
      await page.goto(graphPage(theme));
      await settled(page);
      const at = await nodeAt(page, "p01");
      await page.mouse.click(at.x, at.y, { button: "right" });
      await expect.poll(() => ofType(page, "contextMenu")).toHaveLength(1);
      const [menu] = await ofType(page, "contextMenu");
      expect(menu.target).toEqual({ kind: "node", id: "p01" });
      const point = menu.point as Point;
      expect(Math.abs(point.x - at.x)).toBeLessThan(1);
      expect(Math.abs(point.y - at.y)).toBeLessThan(1);
    });

    test("a dragged node is pinned, and keeps its position when the layout runs again", async ({ page }) => {
      await page.goto(graphPage(theme));
      await settled(page);
      const at = await nodeAt(page, "p08");
      await page.mouse.move(at.x, at.y);
      await page.mouse.down();
      await page.mouse.move(at.x + 60, at.y + 40, { steps: 8 });
      await page.mouse.up();
      await expect.poll(() => ofType(page, "pin")).toEqual([{ type: "pin", id: "p08" }]);
      const position = () =>
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        page.evaluate(() => (window as any).__gu.graph.getNodeAttributes("p08") as { x: number; y: number });
      const dropped = await position();

      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const first = await page.evaluate(() => (((window as any).__gu.graph.__guMark = "first"), (window as any).__gu.rerun()));
      expect(first).toBeUndefined();
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      await page.waitForFunction(() => (window as any).__gu.graph?.__guMark === undefined);
      await settled(page);
      const after = await position();
      expect(after.x).toBe(dropped.x);
      expect(after.y).toBe(dropped.y);
      // The other nodes were laid out again around it
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      expect(await page.evaluate(() => (window as any).__gu.graph.getNodeAttribute("p08", "fixed"))).toBe(true);
    });

    test("a result that arrives mid-drag leaves the new graph's node where its layout put it, and pins nothing", async ({ page }) => {
      await page.goto(graphPage(theme));
      await settled(page);
      const at = await nodeAt(page, "p08");
      await page.mouse.move(at.x, at.y);
      await page.mouse.down();
      // Past the drag tolerance: the drag is under way
      await page.mouse.move(at.x + 30, at.y + 20, { steps: 4 });
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      await page.evaluate(() => (((window as any).__gu.graph.__guMark = "first"), (window as any).__gu.rerun()));
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      await page.waitForFunction(() => (window as any).__gu.graph?.__guMark === undefined);
      await settled(page);
      const position = () =>
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        page.evaluate(() => (window as any).__gu.graph.getNodeAttributes("p08") as { x: number; y: number });
      const laid = await position();
      await page.mouse.move(at.x + 90, at.y + 60, { steps: 6 });
      await page.mouse.up();
      await settled(page);
      const after = await position();
      expect(after.x).toBe(laid.x);
      expect(after.y).toBe(laid.y);
      expect(await ofType(page, "pin")).toEqual([]);
    });
    test("a click with 2 px of jitter on a node pins nothing and selects the node", async ({ page }) => {
      await page.goto(graphPage(theme));
      await settled(page);
      const at = await nodeAt(page, "p08");
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      expect(await page.evaluate(() => (window as any).__gu.selected)).toBeUndefined();
      await page.mouse.move(at.x, at.y);
      await page.mouse.down();
      await page.mouse.move(at.x + 2, at.y, { steps: 2 });
      await page.mouse.up();
      await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
      expect(await ofType(page, "pin")).toEqual([]);
      // It is a click: it selects the node, as one without jitter does
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      expect(await page.evaluate(() => (window as any).__gu.selected)).toBe("p08");
    });

    test("a short box drag keeps its selection through its own lift, and a click on another node right after selects it", async ({ page }) => {
      await page.goto(graphPage(theme));
      await settled(page);
      const plan = await boxPlan(page);
      expect(plan, "three nodes with a bare stage around them").not.toBeNull();
      await page.getByRole("button", { name: "Box select" }).click();
      // Two moves: Sigma reports the lift as a click on the stage, which must not clear the box selection
      await page.mouse.move(plan!.x0, plan!.y0);
      await page.mouse.down();
      await page.mouse.move(plan!.x1, plan!.y1, { steps: 2 });
      await page.mouse.up();
      await expect.poll(() => ofType(page, "selectMany")).toHaveLength(1);
      const ringed = () =>
        page.evaluate(() => {
          // eslint-disable-next-line @typescript-eslint/no-explicit-any
          const { graph, sigma } = (window as any).__gu;
          return (graph.nodes() as string[]).filter((id) => sigma.getNodeState(id).isSelected).sort();
        });
      expect(await ringed()).toEqual(plan!.ids);
      // Inside the 400 ms after the drag, a deliberate click elsewhere is a click, also inside Sigma's double-click
      // time, which counted the drag's own lift as a first click
      await page.waitForTimeout(80);
      await page.mouse.click(plan!.away.x, plan!.away.y);
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      await expect.poll(() => page.evaluate(() => (window as any).__gu.selected)).toBe(plan!.away.id);
    });

    test("lasso select reports the nodes inside its path by lasso with their relationships, and Escape cancels one under way", async ({ page }) => {
      await page.goto(graphPage(theme));
      await settled(page);
      const plan = await boxPlan(page);
      expect(plan, "three nodes with a bare stage around them").not.toBeNull();
      const { x0, y0, x1, y1, ids } = plan!;
      await page.getByRole("button", { name: "Lasso select" }).click();
      const polygon = page.locator(".gu-graph-lasso polygon");

      await page.mouse.move(x0, y0);
      await page.mouse.down();
      await page.mouse.move(x1, y0, { steps: 6 });
      // A straight path so far: drawn, though a box of no height counts as hidden to Playwright
      await expect(polygon).toHaveAttribute("data-on", "");
      await page.keyboard.press("Escape");
      await expect(polygon).not.toHaveAttribute("data-on");
      await page.mouse.move(x1, y1, { steps: 4 });
      await page.mouse.up();
      expect(await ofType(page, "selectMany")).toEqual([]);
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      expect(await page.evaluate(() => (window as any).__gu.selected)).toBeUndefined();

      await page.mouse.move(x0, y0);
      await page.mouse.down();
      for (const [x, y] of [
        [x1, y0],
        [x1, y1],
        [x0, y1],
      ])
        await page.mouse.move(x, y, { steps: 6 });
      await page.mouse.up();
      await expect.poll(() => ofType(page, "selectMany")).toHaveLength(1);
      const [event] = await ofType(page, "selectMany");
      expect((event.ids as string[]).sort()).toEqual(ids);
      expect(event.by).toBe("lasso");
      const among = await page.evaluate((ids) => {
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        const { graph } = (window as any).__gu;
        return (graph.edges() as string[]).filter((e) => ids.includes(graph.source(e)) && ids.includes(graph.target(e)));
      }, ids);
      expect(event.edges).toEqual(among);
    });

    test("box select reports the three nodes inside the rectangle, and Shift+drag does it in click mode", async ({ page }) => {
      await page.goto(graphPage(theme));
      await settled(page);
      const plan = await boxPlan(page);
      expect(plan, "three nodes with a bare stage around them").not.toBeNull();
      const drag = async () => {
        await page.mouse.move(plan!.x0, plan!.y0);
        await page.mouse.down();
        await page.mouse.move(plan!.x1, plan!.y1, { steps: 8 });
        await expect(page.locator(".gu-graph-box")).toBeVisible();
        await page.mouse.up();
      };

      const toggle = page.getByRole("button", { name: "Box select" });
      await expect(toggle).toHaveAttribute("aria-pressed", "false");
      await toggle.click();
      await expect(toggle).toHaveAttribute("aria-pressed", "true");
      await drag();
      await expect.poll(() => ofType(page, "selectMany")).toHaveLength(1);
      const [boxed] = await ofType(page, "selectMany");
      expect((boxed.ids as string[]).sort()).toEqual(plan!.ids);
      expect(plan!.ids).toHaveLength(3);
      await expect(page.locator(".gu-graph-box")).toBeHidden();

      await toggle.click();
      await expect(toggle).toHaveAttribute("aria-pressed", "false");
      await page.keyboard.down("Shift");
      await drag();
      await page.keyboard.up("Shift");
      await expect.poll(() => ofType(page, "selectMany")).toHaveLength(2);
      expect(((await ofType(page, "selectMany"))[1].ids as string[]).sort()).toEqual(plan!.ids);
    });

    test("highlight leaves exactly the matching node lit", async ({ page }) => {
      await page.goto(graphPage(theme, "&highlight=Moreau"));
      await settled(page);
      // Lit: drawn in its own ring colour; dimmed: drawn in a mix of it over the background
      const lit = () =>
        page.evaluate(() => {
          // eslint-disable-next-line @typescript-eslint/no-explicit-any
          const { graph, sigma } = (window as any).__gu;
          return graph.nodes().filter((n: string) => sigma.getNodeDisplayData(n).borderColor === graph.getNodeAttribute(n, "borderColor"));
        });
      await expect.poll(lit).toEqual(["p01"]);
    });

    test("a search moves the camera to its match: framed as far as a frame zooms, and in view", async ({ page }) => {
      await page.goto(graphPage(theme, "&highlight=Moreau"));
      await settled(page);
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const ratio = await page.evaluate(() => (window as any).__gu.sigma.getCamera().getState().ratio);
      expect(ratio).toBeCloseTo(0.25, 3);
      const at = await nodeAt(page, "p01");
      const box = (await page.locator(".gu-graph").boundingBox())!;
      expect(at.x).toBeGreaterThan(box.x);
      expect(at.x).toBeLessThan(box.x + box.width);
      expect(at.y).toBeGreaterThan(box.y);
      expect(at.y).toBeLessThan(box.y + box.height);
    });

    test("hiddenCategories hides those nodes and their edges, without moving any node", async ({ page }) => {
      // One page: the legend's toggle changes hiddenCategories, as an app's would
      await page.goto(graphPage(theme, "&legend=1"));
      await settled(page);
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const before = await page.evaluate(() => (window as any).__gu.graph.export().nodes);
      // Every layout state the graph shows from here on: a layout run would show "running"
      await page.evaluate(() => {
        const graph = document.querySelector(".gu-graph")!;
        const seen: string[] = [];
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        (window as any).__layoutStates = seen;
        new MutationObserver(() => seen.push(graph.getAttribute("data-layout") ?? "")).observe(graph, { attributes: true, attributeFilter: ["data-layout"] });
      });
      await page.getByRole("button", { name: "Hide Topic" }).click();
      const anyHidden = () =>
        page.evaluate(() => {
          // eslint-disable-next-line @typescript-eslint/no-explicit-any
          const { graph, sigma } = (window as any).__gu;
          return graph.nodes().some((n: string) => sigma.getNodeState(n).isHidden);
        });
      await expect.poll(anyHidden).toBe(true);
      await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
      const seen = await page.evaluate(() => {
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        const { graph, sigma } = (window as any).__gu;
        const hidden = graph.nodes().filter((n: string) => sigma.getNodeState(n).isHidden);
        const topics = graph.filterNodes((_n: string, a: { category: string }) => a.category === "Topic");
        const edges = graph.edges().filter((e: string) => sigma.getEdgeState(e).isHidden);
        const touching = graph.edges().filter((e: string) => topics.includes(graph.source(e)) || topics.includes(graph.target(e)));
        return { hidden, topics, edges, touching, nodes: graph.export().nodes };
      });
      expect(seen.topics.length).toBeGreaterThan(0);
      expect(seen.hidden).toEqual(seen.topics);
      expect(seen.edges).toEqual(seen.touching);
      // No layout ran for it, and no node moved
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      expect(await page.evaluate(() => (window as any).__layoutStates)).toEqual([]);
      await expect(page.locator(".gu-graph")).toHaveAttribute("data-layout", "done");
      const xy = (nodes: { key: string; attributes: { x: number; y: number } }[]) => nodes.map((n) => [n.key, n.attributes.x, n.attributes.y]);
      expect(xy(seen.nodes)).toEqual(xy(before));
    });

    test("hovering a node lights its neighbourhood and dims the rest", async ({ page }) => {
      await page.goto(graphPage(theme));
      await settled(page);
      const at = await nodeAt(page, "p01");
      await page.mouse.move(at.x, at.y);
      const dimmed = () =>
        page.evaluate(() => {
          // eslint-disable-next-line @typescript-eslint/no-explicit-any
          const { graph, sigma } = (window as any).__gu;
          const near = new Set(["p01", ...graph.neighbors("p01")]);
          const nodes = graph.nodes();
          const isDim = (n: string) => sigma.getNodeDisplayData(n).borderColor !== graph.getNodeAttribute(n, "borderColor");
          return { near: nodes.filter((n: string) => near.has(n) && isDim(n)), far: nodes.filter((n: string) => !near.has(n) && !isDim(n)) };
        });
      await expect.poll(dimmed).toEqual({ near: [], far: [] });
      // Off the node, nothing is dimmed
      const box = await page.locator(".gu-graph").boundingBox();
      await page.mouse.move(box!.x + box!.width - 30, box!.y + 30);
      await expect
        .poll(() =>
          page.evaluate(() => {
            // eslint-disable-next-line @typescript-eslint/no-explicit-any
            const { graph, sigma } = (window as any).__gu;
            return graph.nodes().filter((n: string) => sigma.getNodeDisplayData(n).borderColor !== graph.getNodeAttribute(n, "borderColor"));
          }),
        )
        .toEqual([]);
    });

    test("with a highlight and a selection, the highlight decides lit and dim and the selection keeps its ring", async ({ page }) => {
      await page.goto(graphPage(theme, "&highlight=Moreau"));
      await settled(page);
      // The search framed the hub: the whole graph again, so the node away from it is on the stage
      await page.getByRole("button", { name: "Fit to view" }).click();
      await settled(page);
      // A node away from the hub: its own neighbourhood would light it and dim the hub without the rule
      const far = await page.evaluate(() => {
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        const { graph } = (window as any).__gu;
        const near = new Set(["p01", ...graph.neighbors("p01")]);
        return graph.nodes().find((n: string) => !near.has(n) && graph.degree(n) > 0) as string;
      });
      const at = await nodeAt(page, far);
      await page.mouse.click(at.x, at.y);
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      await expect.poll(() => page.evaluate(() => (window as any).__gu.selected)).toBe(far);
      const seen = () =>
        page.evaluate((far) => {
          // eslint-disable-next-line @typescript-eslint/no-explicit-any
          const { graph, sigma } = (window as any).__gu;
          const shown = (n: string) => sigma.getNodeDisplayData(n);
          const attr = (n: string, a: string) => graph.getNodeAttribute(n, a);
          return {
            lit: graph.nodes().filter((n: string) => shown(n).fillColor === attr(n, "fillColor")),
            ring: shown(far).borderColor === attr(far, "selectionColor"),
            farDimmed: shown(far).fillColor === attr(far, "dimFillColor"),
            litEdges: graph.edges(far).filter((e: string) => sigma.getEdgeState(e).isLit),
          };
        }, far);
      await expect.poll(seen).toEqual({ lit: ["p01"], ring: true, farDimmed: true, litEdges: [] });
    });

    test("the keyboard reaches the graph: arrows move a cursor, Enter selects, the menu key opens the menu", async ({ page }) => {
      await page.goto(graphPage(theme));
      await settled(page);
      await tabToGraph(page);
      const status = page.getByRole("status", { name: "Graph cursor" });
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const order: string[] = await page.evaluate(() => (window as any).__gu.graph.nodes());
      // The first arrow puts the cursor on the first node, in the result order
      await page.keyboard.press("ArrowRight");
      await expect.poll(() => cursorNode(page)).toBe(order[0]);
      await expect(status).toHaveText(new RegExp(`, Person, 1 of ${order.length}$`));
      // Each arrow moves to a node on that side of the cursor, on screen
      for (const [key, side] of [
        ["ArrowRight", "x"],
        ["ArrowDown", "y"],
        ["ArrowLeft", "-x"],
        ["ArrowUp", "-y"],
      ] as const) {
        const from = (await cursorNode(page))!;
        const was = await nodeAt(page, from);
        await page.keyboard.press(key);
        const to = await cursorNode(page);
        if (to === from) continue;
        const now = await nodeAt(page, to!);
        const along = side.endsWith("x") ? now.x - was.x : now.y - was.y;
        expect(side.startsWith("-") ? -along : along, `${key} from ${from} to ${to}`).toBeGreaterThan(0);
      }
      await page.keyboard.press("End");
      await expect.poll(() => cursorNode(page)).toBe(order[order.length - 1]);
      await expect(status).toHaveText(new RegExp(`, ${order.length} of ${order.length}$`));
      await page.keyboard.press("Home");
      await expect.poll(() => cursorNode(page)).toBe(order[0]);
      // Drawn as a hover: the cursor's neighbourhood stays lit and a node outside it dims
      const drawn = await page.evaluate((id) => {
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        const { graph, sigma } = (window as any).__gu;
        const near = new Set([id, ...graph.neighbors(id)]);
        return {
          near: [...near].some((n) => sigma.getNodeState(n).isDimmed),
          far: graph
            .nodes()
            .filter((n: string) => !near.has(n))
            .every((n: string) => sigma.getNodeState(n).isDimmed),
        };
      }, order[0]);
      expect(drawn).toEqual({ near: false, far: true });
      // Enter selects it, as a click does
      await page.keyboard.press("Enter");
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      await expect.poll(() => page.evaluate(() => (window as any).__gu.selected)).toBe(order[0]);
      // The menu key and Shift+F10 open the context menu at the node
      const at = await nodeAt(page, order[0]);
      await page.keyboard.press("ContextMenu");
      await page.keyboard.press("Shift+F10");
      await expect.poll(() => ofType(page, "contextMenu")).toHaveLength(2);
      for (const menu of await ofType(page, "contextMenu")) {
        expect(menu.target).toEqual({ kind: "node", id: order[0] });
        const point = menu.point as Point;
        expect(Math.abs(point.x - at.x)).toBeLessThan(1);
        expect(Math.abs(point.y - at.y)).toBeLessThan(1);
      }
      // Escape clears the cursor; the selection stays
      await page.keyboard.press("Escape");
      await expect.poll(() => cursorNode(page)).toBeNull();
      await expect(status).toHaveText("");
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      expect(await page.evaluate(() => (window as any).__gu.selected)).toBe(order[0]);
    });

    test("the cursor on a node off screen pans it into view, clear of the floating controls, keeping the zoom", async ({ page }) => {
      await page.goto(graphPage(theme));
      await settled(page);
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const first: string = await page.evaluate(() => (window as any).__gu.graph.nodes()[0]);
      await zoomOnto(page, first);
      await tabToGraph(page);
      // The first arrow lands on a node in view: the camera stays
      await page.keyboard.press("ArrowRight");
      await expect.poll(() => cursorNode(page)).toBe(first);
      expect(await cameraUpdates(page)).toBe(0);
      const { id, updates } = await arrowToOffScreen(page);
      const place = await placeOf(page, id);
      expect(place).toMatchObject({ inside: true, underControl: false });
      expect(place.camera.ratio).toBeCloseTo(0.1, 6);
      // Animated: more than one step
      expect(updates).toBeGreaterThan(1);
    });

    test("under reduced motion the cursor's pan is a single camera move", async ({ page }) => {
      await page.emulateMedia({ reducedMotion: "reduce" });
      await page.goto(graphPage(theme));
      await settled(page);
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const first: string = await page.evaluate(() => (window as any).__gu.graph.nodes()[0]);
      await zoomOnto(page, first);
      await tabToGraph(page);
      await page.keyboard.press("ArrowRight");
      await expect.poll(() => cursorNode(page)).toBe(first);
      const { id, updates } = await arrowToOffScreen(page);
      expect(updates).toBe(1);
      expect(await placeOf(page, id)).toMatchObject({ inside: true, underControl: false });
    });

    test("focusTarget takes focus, and a click on the graph leaves it alone", async ({ page }) => {
      await page.goto(graphPage(theme));
      await settled(page);
      const at = await nodeAt(page, "p01");
      await page.mouse.click(at.x, at.y);
      const focused = () => page.evaluate(() => document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.tagName);
      expect(await focused()).toBe("BODY");
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      await page.evaluate(() => (window as any).__gu.focusTarget().focus());
      await expect(page.getByRole("group", { name: "Graph canvas" })).toBeFocused();
    });

    test("a press and drag on the graph takes focus out of a text field, without the ring, so a key types nothing there", async ({ page }) => {
      await page.goto(graphPage(theme));
      await settled(page);
      // A keyboard cursor from before, which a pointer's focus doesn't show
      await tabToGraph(page);
      await page.keyboard.press("ArrowRight");
      await expect.poll(() => cursorNode(page)).not.toBeNull();
      const query = await queryField(page);
      await query.pressSequentially("MATCH (n)");
      expect(await cursorNode(page)).toBeNull();
      const plan = (await boxPlan(page))!;
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const cameraX = () => page.evaluate(() => (window as any).__gu.sigma.getCamera().getState().x as number);
      const before = await cameraX();
      await page.mouse.move(plan.x0, plan.y0);
      await page.mouse.down();
      await page.mouse.move(plan.x0 + 40, plan.y0 + 30, { steps: 6 });
      await page.mouse.up();
      const canvas = page.getByRole("group", { name: "Graph canvas" });
      await expect(canvas).toBeFocused();
      // The drag still pans
      expect(await cameraX()).not.toBe(before);
      await page.keyboard.press("s");
      await expect(query).toHaveValue("MATCH (n)");
      // A pointer's focus: no ring and no keyboard cursor, until a key the canvas takes
      expect(await canvas.evaluate((el) => getComputedStyle(el).outlineStyle)).toBe("none");
      expect(await cursorNode(page)).toBeNull();
      await page.keyboard.press("ArrowRight");
      await expect.poll(() => cursorNode(page)).not.toBeNull();
      expect(await canvas.evaluate((el) => getComputedStyle(el).outlineStyle)).toBe("solid");
    });

    test("connectFrom draws a hairline to the pointer, and a click on another node reports the pair", async ({ page }) => {
      await page.goto(graphPage(theme, "&connect=p01"));
      await settled(page);
      const target = await nodeAt(page, "j02");
      await page.mouse.move(target.x - 40, target.y - 40);
      await page.mouse.move(target.x - 30, target.y - 30);
      // The hairline runs from the hub to the pointer, in stage pixels
      const stage = (await page.locator(".gu-graph-stage").boundingBox())!;
      const from = await nodeAt(page, "p01");
      const line = page.locator(".gu-graph-connect line");
      const end = async (name: string) => Number(await line.getAttribute(name));
      // Within 1 px: the line's ends are fractional pixels
      const off = async (name: string, want: number) => Math.abs((await end(name)) - want);
      await expect.poll(() => off("x2", target.x - 30 - stage.x)).toBeLessThanOrEqual(1);
      expect(await off("y2", target.y - 30 - stage.y)).toBeLessThanOrEqual(1);
      expect(await off("x1", from.x - stage.x)).toBeLessThanOrEqual(1);
      expect(await off("y1", from.y - stage.y)).toBeLessThanOrEqual(1);
      await page.mouse.click(target.x, target.y);
      await expect.poll(() => ofType(page, "connect")).toEqual([{ type: "connect", source: "p01", target: "j02" }]);
      await expect(page.locator(".gu-graph-connect")).toHaveCount(0);
    });

    test("Escape cancels a connect: the next click selects and nothing is connected", async ({ page }) => {
      await page.goto(graphPage(theme, "&connect=p01"));
      await settled(page);
      await expect(page.locator(".gu-graph-connect")).toHaveCount(1);
      await page.keyboard.press("Escape");
      await expect(page.locator(".gu-graph-connect")).toHaveCount(0);
      const target = await nodeAt(page, "j02");
      await page.mouse.click(target.x, target.y);
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      await expect.poll(() => page.evaluate(() => (window as any).__gu.selected)).toBe("j02");
      expect(await ofType(page, "connect")).toEqual([]);
      expect(await ofType(page, "connectCancel")).toHaveLength(1);
    });
  });

  test.describe(`graph touch ${theme}`, () => {
    test.skip(({ viewport }) => (viewport?.width ?? 0) >= 900, "phone only");
    test.use({ hasTouch: true });

    test("a long press opens the context menu, and the lift that ends it does not select", async ({ page }) => {
      await page.goto(graphPage(theme));
      await settled(page);
      const at = await nodeAt(page, "p01");
      // The press and the 400 ms window after it run on Playwright's clock, not on real time
      await page.clock.install();
      const cdp = await page.context().newCDPSession(page);
      await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: at.x, y: at.y }] });
      await page.clock.runFor(700);
      await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
      await expect.poll(() => ofType(page, "contextMenu")).toHaveLength(1);
      expect((await ofType(page, "contextMenu"))[0].target).toEqual({ kind: "node", id: "p01" });
      // Past the 400 ms window: had the lift counted as a click, it would have selected by now
      await page.clock.runFor(500);
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      expect(await page.evaluate(() => (window as any).__gu.selected)).toBeUndefined();
      // A tap afterwards selects as usual
      await page.touchscreen.tap(at.x, at.y);
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      await expect.poll(() => page.evaluate(() => (window as any).__gu.selected)).toBe("p01");
    });
  });
}

// Live drag: kosmeo's classic lets the graph follow a dragged node, while the layout runs and once it is done
test.describe("live drag", () => {
  test.skip(({ viewport }) => (viewport?.width ?? 0) < 900, "desktop only");

  /** Every node's place in graph units. */
  const places = (page: Page): Promise<Record<string, [number, number]>> =>
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    page.evaluate(() => Object.fromEntries((window as any).__gu.graph.mapNodes((id: string, a: { x: number; y: number }) => [id, [a.x, a.y]])));
  const moved = (a: Record<string, [number, number]>, b: Record<string, [number, number]>) =>
    Object.keys(a).filter((id) => a[id][0] !== b[id][0] || a[id][1] !== b[id][1]);
  const near = (a: [number, number], b: [number, number]) => Math.hypot(a[0] - b[0], a[1] - b[1]) < 1e-3;

  /** Presses `id`, moves the pointer by (dx, dy) in `steps`, and leaves it held. */
  async function hold(page: Page, id: string, dx: number, dy: number, steps = 10) {
    const at = await nodeAt(page, id);
    await page.mouse.move(at.x, at.y);
    await page.mouse.down();
    await page.mouse.move(at.x + dx, at.y + dy, { steps });
  }

  // The node stays under the pointer, also while kosmeo moves its neighbours (the graph's extent changes under the drag)
  for (const layout of ["classic", "kosmeo", "multilevel", "stress", "springs", "tree", "radial", "balloon", "layered", "circle", "focus", "grouped"]) {
    test(`under ${layout}, a dragged node stays under the pointer and is dropped there`, async ({ page }) => {
      await page.goto(graphPage("dark", `&layout=${layout}`));
      await settled(page);
      // Sigma's drag starts at the first move past the press, from where the node then is
      const start = await nodeAt(page, "p08");
      await hold(page, "p08", 6, 4, 1);
      const at = await nodeAt(page, "p08");
      await page.mouse.move(start.x + 66, start.y + 44, { steps: 10 });
      const off = async () => {
        const now = await nodeAt(page, "p08");
        return Math.hypot(now.x - (at.x + 60), now.y - (at.y + 40));
      };
      await page.waitForTimeout(300);
      expect(await off()).toBeLessThan(2);
      await page.mouse.up();
      await page.waitForTimeout(300);
      expect(await off()).toBeLessThan(2);
    });
  }

  test("after the layout is done, the nodes near a dragged one follow it and the far ones stay exactly where they were", async ({ page }) => {
    await page.goto(graphPage("dark"));
    await settled(page);
    const before = await places(page);
    await hold(page, "p08", 120, 70);
    // w07 is p08's neighbour; p16 and p17 are four or more hops away (the fixture's drag roles)
    await expect.poll(async () => moved(before, await places(page))).toContain("w07");
    const held = await places(page);
    expect(held.p16).toEqual(before.p16);
    expect(held.p17).toEqual(before.p17);
    await page.mouse.up();
    await expect.poll(() => ofType(page, "pin")).toEqual([{ type: "pin", id: "p08" }]);
    // Released, it stays pinned where it was dropped while the graph settles around it
    const dropped = (await places(page)).p08;
    await page.waitForTimeout(500);
    expect(near((await places(page)).p08, dropped)).toBe(true);
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    expect(await page.evaluate(() => (window as any).__gu.graph.getNodeAttribute("p08", "fixed"))).toBeUndefined();
  });

  test("an unpin frees the dropped node: kosmeo relaxes it back among its neighbours", async ({ page }) => {
    await page.goto(graphPage("dark"));
    await settled(page);
    await hold(page, "p08", 160, 90);
    await page.mouse.up();
    await expect.poll(() => ofType(page, "pin")).toHaveLength(1);
    await page.waitForTimeout(500);
    const dropped = await places(page);
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    await page.evaluate(() => (window as any).__gu.unpin("p08"));
    await expect.poll(async () => near((await places(page)).p08, dropped.p08)).toBe(false);
    const freed = await places(page);
    expect(freed.p16).toEqual(dropped.p16);
  });

  test("a drag while the layout runs keeps it running, and the node ends where it was dropped", async ({ page }) => {
    // kosmeo's worker is held right after it says the layout drags, on a synchronous request the test answers once the
    // drag is done, so the drag lands mid-run however slow the machine: it waits in the worker and takes effect
    // between two batches once the worker goes on
    let release = () => {};
    const released = new Promise<void>((resolve) => (release = resolve));
    let held = () => {};
    const heldNow = new Promise<void>((resolve) => (held = resolve));
    await page.route("**/__kosmeo-hold", async (route) => {
      held();
      await released;
      await route.fulfill({ body: "" });
    });
    const holdAfterStart = () => {
      const scope = self as unknown as { postMessage(m: unknown, t?: Transferable[]): void };
      const post = scope.postMessage.bind(scope);
      scope.postMessage = (message, transfer) => {
        post(message, transfer);
        if (message && typeof message === "object" && "canDrag" in message) {
          const hold = new XMLHttpRequest();
          hold.open("GET", "/__kosmeo-hold", false);
          hold.send();
        }
      };
    };
    // In the worker's own script, ahead of its code: patched once the worker started, it could say it drags first
    await page.route(/engine-(wasm|js)\.worker\.ts/, async (route) => {
      const response = await route.fetch();
      await route.fulfill({ response, body: `(${holdAfterStart})();\n${await response.text()}` });
    });
    await page.goto(graphPage("dark", "&nodes=300&edges=600&earlystart=0"));
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    await page.waitForFunction(() => !!(window as any).__gu?.sigma);
    await heldNow;
    const state = () => page.locator(".gu-graph").getAttribute("data-layout");
    expect(await state()).not.toBe("done");
    await hold(page, "n0", 70, 40, 6);
    // The drag did not stop the run, as it does where kosmeo can't drag the layout
    expect(await state()).not.toBe("done");
    await page.mouse.up();
    const [pin] = await ofType(page, "pin");
    const id = pin.id as string;
    const dropped = (await places(page))[id];
    release();
    await expect(page.locator(".gu-graph")).toHaveAttribute("data-layout", "done", { timeout: 15_000 });
    await settled(page);
    expect(near((await places(page))[id], dropped)).toBe(true);
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    expect(await page.evaluate(() => (window as any).__gu.drawing().stopped)).toBeNull();
  });

  test("with a type hidden (2.5D) the drag is live too: the near nodes follow, the far ones stay, the node is pinned", async ({ page }) => {
    await page.goto(graphPage("dark", "&layout=classic&layers=Lab"));
    await settled(page);
    const before = await places(page);
    await hold(page, "p08", 120, 70);
    await expect.poll(async () => moved(before, await places(page))).toContain("w07");
    const held = await places(page);
    expect(held.p16).toEqual(before.p16);
    expect(held.p17).toEqual(before.p17);
    await page.mouse.up();
    await expect.poll(() => ofType(page, "pin")).toEqual([{ type: "pin", id: "p08" }]);
    const dropped = (await places(page)).p08;
    await page.waitForTimeout(500);
    expect(near((await places(page)).p08, dropped)).toBe(true);
  });
});
