import { expect, test, type Page } from "@playwright/test";
import { mixOver } from "../../src/colour/mix.js";
import { DARK, LIGHT } from "../../src/theme/palette.js";
import { seedPosition } from "../../src/graph/model.js";
import { VIEW_NOTES } from "../../src/graph/texts.js";
import { NATURAL_SCALE } from "../../src/graph/labels.js";
import { research } from "../fixtures/research.js";

const LAYOUT_NOTE = VIEW_NOTES.layout;
// The fixture's roles (tests/fixtures/research.ts): the hub, e0's target (a neighbour) and a node not next to the hub
const HUB = "p01";
const NEIGHBOUR = "w01";
const NOT_NEIGHBOUR = "j02";

// The demo sets window.__gu = { graph, sigma, selected } on the graph page; these tests read it through evaluate
type Pos = [string, number, number];

const page_ = (params: string) => `/?part=graph&${params}`;

/** Wait until the renderer is up and the layout has stopped. */
async function settled(page: Page) {
  await page.waitForFunction(() => {
    const root = document.querySelector(".gu-graph");
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    return !!(window as any).__gu?.sigma && root?.getAttribute("data-layout") === "done";
  });
  // The camera fitted and still: a kosmeo layout is done before the fit after it has run
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  await page.evaluate(() => (window as any).__gu.settled());
  await page.evaluate(() => document.fonts.ready);
  // Two frames, so the last positions are drawn
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
}

function positions(page: Page): Promise<Pos[]> {
  return page.evaluate(() => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const { graph } = (window as any).__gu;
    return graph.nodes().map((n: string) => [n, graph.getNodeAttribute(n, "x"), graph.getNodeAttribute(n, "y")]);
  });
}

function camera(page: Page) {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  return page.evaluate(() => (window as any).__gu.sigma.getCamera().getState());
}

/** Mark the current Sigma, so a test can tell whether a later one is the same instance. */
function markSigma(page: Page) {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  return page.evaluate(() => ((window as any).__gu.sigma.__guMark = "first"));
}

function sigmaMark(page: Page) {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  return page.evaluate(() => (window as any).__gu.sigma.__guMark ?? null);
}

test("the demo lays its graph out and draws it", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator(".gu-graph")).toHaveAttribute("data-layout", "done", { timeout: 30_000 });
  await expect(page.locator(".gu-graph canvas").first()).toBeVisible();
});

for (const theme of ["dark", "light"] as const) {
  test(`graph ${theme} screenshot`, async ({ page }, info) => {
    await page.goto(page_(`theme=${theme}`));
    await settled(page);
    await expect(page).toHaveScreenshot(`graph-${theme}-${info.project.name}.png`);
  });
}

test("labels never cross a node or another label", async ({ page }, info) => {
  await page.goto(page_("theme=dark"));
  await settled(page);
  const found = await page.evaluate(() => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const { graph, sigma } = (window as any).__gu;
    const ctx = document.createElement("canvas").getContext("2d")!;
    ctx.font = `500 11px ${getComputedStyle(document.documentElement).getPropertyValue("--gu-font-mono")}`;
    const { width, height } = sigma.getDimensions();
    type Box = [number, number, number, number];
    const hit = (a: Box, b: Box) => a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];
    const nodes: { id: string; box: Box }[] = [];
    const labels: { id: string; box: Box }[] = [];
    graph.forEachNode((id: string, attrs: { x: number; y: number; label: string }) => {
      const d = sigma.getNodeDisplayData(id);
      const p = sigma.graphToViewport({ x: attrs.x, y: attrs.y });
      const r = sigma.scaleSize(d.size);
      nodes.push({ id, box: [p.x - r, p.y - r, p.x + r, p.y + r] });
      if (d.labelVisibility !== "visible") return;
      const w = ctx.measureText(attrs.label).width;
      // Beside the node at mid-height, or above or below it, centred
      const side = d.labelPosition;
      if (side === "above" || side === "below") {
        const y0 = side === "above" ? p.y - r - 6 - 12 : p.y + r + 6;
        labels.push({ id: attrs.label, box: [p.x - w / 2, y0, p.x + w / 2, y0 + 12] });
        return;
      }
      const x0 = side === "left" ? p.x - r - 6 - w : p.x + r + 6;
      labels.push({ id: attrs.label, box: [x0, p.y - 6, x0 + w, p.y + 6] });
    });
    const problems: string[] = [];
    for (const l of labels) {
      if (l.box[0] < 0 || l.box[2] > width || l.box[1] < 0 || l.box[3] > height) problems.push(`${l.id} leaves the stage`);
      for (const o of labels) if (o !== l && hit(l.box, o.box)) problems.push(`${l.id} crosses label ${o.id}`);
      for (const n of nodes) if (graph.getNodeAttribute(n.id, "label") !== l.id && hit(l.box, n.box)) problems.push(`${l.id} crosses node ${n.id}`);
    }
    return { shown: labels.map((l) => l.id).sort(), problems };
  });
  info.annotations.push({ type: "labels shown", description: found.shown.join(", ") });
  console.log(`labels shown (${info.project.name}): ${found.shown.length}/${research.nodes.length}: ${found.shown.join(", ")}`);
  expect(found.problems).toEqual([]);
  // Measured on the fixture when this spec moved to the kit: 41 of 48 shown on a desktop, 14 on a phone
  expect(found.shown.length).toBeGreaterThanOrEqual(12);
});

test("the Labels switch takes the captions off but the hovered node's, and puts them back", async ({ page }) => {
  await page.goto(page_("theme=dark&toggles=1"));
  await settled(page);
  const shown = () =>
    page.evaluate(() => {
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const { graph, sigma } = (window as any).__gu;
      return (graph.nodes() as string[]).filter((id) => sigma.getNodeDisplayData(id).labelVisibility === "visible");
    });
  const before = (await shown()).length;
  expect(before).toBeGreaterThanOrEqual(12);
  const labels = page.getByRole("button", { name: "Labels" });
  await expect(labels).toHaveAttribute("aria-pressed", "true");
  await labels.click();
  await expect(labels).toHaveAttribute("aria-pressed", "false");
  await expect.poll(async () => (await shown()).length).toBe(0);
  // The node under the pointer still says its name
  const at = await page.evaluate((id) => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const { graph, sigma } = (window as any).__gu;
    const p = sigma.graphToViewport({ x: graph.getNodeAttribute(id, "x"), y: graph.getNodeAttribute(id, "y") });
    const box = document.querySelector(".gu-graph-stage")!.getBoundingClientRect();
    return { x: box.left + p.x, y: box.top + p.y };
  }, HUB);
  await page.mouse.move(at.x, at.y);
  await expect.poll(shown).toEqual([HUB]);
  await page.mouse.move(1, 1);
  await labels.click();
  await expect.poll(async () => (await shown()).length).toBe(before);
});

test("fit() frames the graph as the Fit button does", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(page_("theme=dark"));
  await settled(page);
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const camera = () => page.evaluate(() => (window as any).__gu.sigma.getCamera().getState() as { x: number; y: number; ratio: number });
  await page.getByRole("button", { name: "Fit to view" }).click();
  const fitted = await camera();
  await page.getByRole("button", { name: "Zoom in" }).click();
  await page.getByRole("button", { name: "Zoom in" }).click();
  expect((await camera()).ratio).toBeLessThan(fitted.ratio);
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  await page.evaluate(() => (window as any).__gu.fit());
  const after = await camera();
  for (const key of ["x", "y", "ratio"] as const) expect(after[key]).toBeCloseTo(fitted[key], 6);
});

/** Each edge's drawn length over its length in layout units, and how far the nodes' middle is from the stage's. */
function drawnScale(page: Page) {
  return page.evaluate(() => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const { graph, sigma } = (window as any).__gu;
    const at = (n: string) => ({ x: graph.getNodeAttribute(n, "x"), y: graph.getNodeAttribute(n, "y") });
    // A self-loop has no length
    const scales = graph
      .filterEdges((_e: string, _a: unknown, s: string, t: string) => s !== t)
      .map((e: string) => {
        const [a, b] = [at(graph.source(e)), at(graph.target(e))];
        const [p, q] = [sigma.graphToViewport(a), sigma.graphToViewport(b)];
        return Math.hypot(p.x - q.x, p.y - q.y) / Math.hypot(a.x - b.x, a.y - b.y);
      });
    const shown = graph.nodes().map((n: string) => sigma.graphToViewport(at(n)));
    const xs = shown.map((p: { x: number }) => p.x);
    const ys = shown.map((p: { y: number }) => p.y);
    const { width, height } = sigma.getDimensions();
    const off = Math.hypot((Math.min(...xs) + Math.max(...xs)) / 2 - width / 2, (Math.min(...ys) + Math.max(...ys)) / 2 - height / 2);
    return { low: Math.min(...scales), high: Math.max(...scales), off };
  });
}

for (const [nodes, edges] of [
  [3, 2],
  [5, 4],
] as const) {
  test(`${nodes} nodes are drawn at no more than NATURAL_SCALE px per layout unit, centred, and stretched with fitNatural off`, async ({ page }) => {
    await page.goto(page_(`theme=dark&nodes=${nodes}&edges=${edges}`));
    await settled(page);
    const natural = await drawnScale(page);
    // NATURAL_SCALE pixels per layout unit, give or take the room Sigma keeps for the nodes' own size
    expect(natural.high).toBeLessThanOrEqual(NATURAL_SCALE * 1.001);
    expect(natural.low).toBeGreaterThan(NATURAL_SCALE * 0.9);
    expect(natural.off).toBeLessThan(2);

    await page.goto(page_(`theme=dark&nodes=${nodes}&edges=${edges}&natural=0`));
    await settled(page);
    // Off, the stage's size alone decides: larger than the cap, on a phone too
    expect((await drawnScale(page)).low).toBeGreaterThan(natural.high * 1.02);
  });
}

test.describe("interaction", () => {
  test.skip(({ viewport }) => (viewport?.width ?? 0) < 900, "desktop only");

  test("theme switch repaints in place", async ({ page }) => {
    await page.goto(page_("theme=dark"));
    await settled(page);
    await markSigma(page);
    const pos = await positions(page);
    const cam = await camera(page);
    // What Sigma draws (its display data after the refresh), not only what the graphology model holds
    const fill = () =>
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      page.evaluate((id) => (window as any).__gu.sigma.getNodeDisplayData(id).fillColor as string, HUB);
    const darkFill = await fill();
    expect(darkFill).toBe(mixOver(DARK.data[0], DARK.background, 0.38));

    await page.getByRole("button", { name: "Switch to light theme" }).click();
    await expect.poll(fill).toBe(mixOver(LIGHT.data[0], LIGHT.background, 0.38));
    expect(await positions(page)).toEqual(pos);
    expect(await camera(page)).toEqual(cam);
    expect(await sigmaMark(page)).toBe("first");
    expect(await page.locator(".gu-graph").getAttribute("data-layout")).toBe("done");
  });

  test("theme switch while the layout settles", async ({ page }) => {
    // kosmeo's run is over in a moment: its worker's updates wait in a queue the test lets through one at a time, and
    // the last one (done) never comes, so the layout is still running for the whole test
    await page.addInitScript(() => {
      const queue: MessageEvent[] = [];
      const own = new WeakSet<Event>();
      const Base = window.Worker;
      window.Worker = class extends Base {
        constructor(...args: ConstructorParameters<typeof Worker>) {
          super(...args);
          // First listener: the view's own (onmessage, set later) only hear what the test lets through
          this.addEventListener("message", (e: MessageEvent) => {
            if (own.has(e) || !e.data || typeof e.data !== "object" || !("positions" in e.data)) return;
            e.stopImmediatePropagation();
            queue.push(e);
          });
          // eslint-disable-next-line @typescript-eslint/no-explicit-any
          (window as any).__step = () => {
            const next = queue[0];
            if (!next || next.data.done === true) return false;
            queue.shift();
            const again = new MessageEvent("message", { data: next.data });
            own.add(again);
            this.dispatchEvent(again);
            return true;
          };
        }
      };
    });
    await page.goto(page_("theme=dark&nodes=800&edges=2400&cap=600000"));
    // kosmeo starts before the renderer: running, with the renderer up
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    await page.waitForFunction(() => document.querySelector(".gu-graph")?.getAttribute("data-layout") === "running" && !!(window as any).__gu?.sigma);
    await markSigma(page);
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const step = () => page.evaluate(() => (window as any).__step?.() === true);
    // The graph's insertion order is the seed order: a frame of progress moves every node off its seed
    const atSeed = (pos: Pos[]) =>
      pos.filter(([, x, y], i) => {
        const seed = seedPosition(i);
        return Math.abs(x - seed.x) < 1e-9 && Math.abs(y - seed.y) < 1e-9;
      });
    await expect.poll(async () => (await step(), atSeed(await positions(page)).length)).toBe(0);
    const cam = await camera(page);
    await page.getByRole("button", { name: "Switch to light theme" }).click();
    await expect.poll(() => page.evaluate(() => document.documentElement.dataset.theme)).toBe("light");

    expect(await page.locator(".gu-graph").getAttribute("data-layout")).toBe("running");
    expect(await sigmaMark(page)).toBe("first");
    expect(await camera(page)).toEqual(cam);
    const pos = await positions(page);
    expect(pos).toHaveLength(800);
    // No node is back at its seed: the switch did not restart the layout
    expect(atSeed(pos)).toEqual([]);
    // And the layout carries on: its next frame moves the nodes after the switch
    expect(await step(), "a frame of progress left to let through").toBe(true);
    await expect.poll(() => positions(page)).not.toEqual(pos);
  });

  test("selection lights the path", async ({ page }) => {
    await page.goto(page_("theme=dark"));
    await settled(page);
    const at = await page.evaluate((hub) => {
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const { graph, sigma } = (window as any).__gu;
      const p = sigma.graphToViewport({ x: graph.getNodeAttribute(hub, "x"), y: graph.getNodeAttribute(hub, "y") });
      const box = sigma.getContainer().getBoundingClientRect();
      return { x: box.left + p.x, y: box.top + p.y };
    }, HUB);
    await page.mouse.click(at.x, at.y);
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    await expect.poll(() => page.evaluate(() => (window as any).__gu.selected)).toBe(HUB);
    const degree = research.edges.filter((e) => e.source === HUB || e.target === HUB).length;
    // The view applies the selection after React commits and Sigma draws it on the next frame: wait for the drawn state
    await expect
      .poll(() =>
        page.evaluate((hub) => {
          // eslint-disable-next-line @typescript-eslint/no-explicit-any
          const { graph, sigma } = (window as any).__gu;
          return graph.edges(hub).map((e: string) => sigma.getEdgeDisplayData(e).color);
        }, HUB),
      )
      .toEqual(Array(degree).fill(DARK.highlight));

    const seen = await page.evaluate(
      ([hub, near, far]) => {
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        const { graph, sigma } = (window as any).__gu;
        const incident = graph.edges(hub).map((e: string) => sigma.getEdgeDisplayData(e).color);
        // Not the hub's, and between two categories: an edge inside one category carries its tint (the density's edgeTint)
        const category = (n: string) => graph.getNodeAttribute(n, "category");
        const other = graph
          .edges()
          .find((e: string) => graph.source(e) !== hub && graph.target(e) !== hub && category(graph.source(e)) !== category(graph.target(e)));
        const display = (n: string) => sigma.getNodeDisplayData(n);
        return {
          incident,
          otherEdge: sigma.getEdgeDisplayData(other).color,
          farRing: graph.getNodeAttribute(far, "borderColor"),
          far: display(far).borderColor,
          nearRing: graph.getNodeAttribute(near, "borderColor"),
          near: display(near).borderColor,
          hub: display(hub).borderColor,
        };
      },
      [HUB, NEIGHBOUR, NOT_NEIGHBOUR],
    );
    expect(seen.incident.length).toBe(degree);
    for (const c of seen.incident) expect(c).toBe(DARK.highlight);
    expect(seen.otherEdge).toBe(mixOver(DARK.edge, DARK.background, 0.28));
    // NOT_NEIGHBOUR is not a neighbour of the hub; NEIGHBOUR is
    expect(seen.far).toBe(mixOver(seen.farRing, DARK.background, 0.28));
    expect(seen.near).toBe(seen.nearRing);
    expect(seen.hub).toBe(DARK.selection);

    // A click on the empty stage clears the selection (after the double-click window, so it is a click)
    await page.waitForTimeout(400);
    const box = await page.locator(".gu-graph").boundingBox();
    await page.mouse.click(box!.x + box!.width - 60, box!.y + 60);
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    await expect.poll(() => page.evaluate(() => (window as any).__gu.selected)).toBe(null);
  });

  test("the density waits for a full refresh to be drawn before it writes, with no page error", async ({ page }) => {
    const errors: string[] = [];
    page.on("pageerror", (e) => errors.push(e.message));
    await page.goto(page_("theme=dark"));
    await settled(page);
    // As lighting a match does: a state change refreshes every edge in full, and Sigma indexes them on its next frame.
    // With that frame held, the density's measure lands before it
    await page.evaluate(() => {
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const w = window as any;
      const { graph, sigma } = w.__gu;
      // Every edge's alpha off what the density measures (in place, with no event), so its next measure writes them all
      graph.forEachEdge((_e: string, a: { inkAlpha?: number }) => void (a.inkAlpha = 0.123));
      w.__heldFrame = window.requestAnimationFrame;
      window.requestAnimationFrame = () => 0;
      sigma.refresh({ schedule: true });
      sigma.emit("afterRender");
    });
    await page.waitForTimeout(600);
    expect(errors).toEqual([]);
    await page.evaluate(() => {
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const w = window as any;
      window.requestAnimationFrame = w.__heldFrame;
      w.__gu.sigma.refresh({ schedule: true });
    });
    // Once drawn, the measure writes
    await expect
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      .poll(() => page.evaluate(() => (window as any).__gu.graph.someEdge((_e: string, a: { inkAlpha?: number }) => a.inkAlpha === 0.123)))
      .toBe(false);
    expect(errors).toEqual([]);
  });

  test("zoom controls move the camera and fit restores it", async ({ page }) => {
    await page.goto(page_("theme=dark"));
    await settled(page);
    const start = (await camera(page)).ratio;
    await page.getByRole("button", { name: "Zoom in" }).click();
    await expect.poll(async () => (await camera(page)).ratio).toBeLessThan(start);
    await page.getByRole("button", { name: "Fit to view" }).click();
    await expect.poll(async () => (await camera(page)).ratio).toBeCloseTo(start, 5);
    await page.getByRole("button", { name: "Zoom out" }).click();
    await expect.poll(async () => (await camera(page)).ratio).toBeGreaterThan(start);
  });
});

test.describe("reduced motion", () => {
  test.skip(({ viewport }) => (viewport?.width ?? 0) < 900, "desktop only");
  test.use({ reducedMotion: "reduce" });

  test("reduced motion shows positions at once", async ({ page }) => {
    // The positions the stage first shows, taken in the frame it shows
    await page.addInitScript(() => {
      new MutationObserver((_records, observer) => {
        const stage = document.querySelector<HTMLElement>(".gu-graph-stage");
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        const graph = (window as any).__gu?.graph;
        if (!stage || !graph || stage.style.visibility === "hidden") return;
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        (window as any).__firstShown = graph.mapNodes((id: string, a: { x: number; y: number }) => [id, a.x, a.y]);
        observer.disconnect();
      }).observe(document, { subtree: true, attributes: true, childList: true, attributeFilter: ["style"] });
    });
    await page.goto(page_("theme=dark"));
    await settled(page);
    // The fixture is laid out before it shows: it never moves in view, and a graph this small needs no layout note
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    expect(await page.evaluate(() => (window as any).__firstShown)).toEqual(await positions(page));
    await expect(page.locator(".gu-graph-stage")).toHaveCSS("visibility", "visible");
    await expect(page.getByText(LAYOUT_NOTE)).toHaveCount(0);
    const graph = page.locator(".gu-graph");
    const first = await graph.screenshot();
    await page.waitForTimeout(150);
    const second = await graph.screenshot();
    expect(second.equals(first)).toBe(true);
  });

  test("a large graph lays out behind the layout note", async ({ page }) => {
    // What shows while the layout runs, recorded as it happens: kosmeo lays 1,500 nodes out in a few frames
    await page.addInitScript((note) => {
      const seen = { note: false, renders: 0 };
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      (window as any).__hold = seen;
      let counting = false;
      new MutationObserver(() => {
        const root = document.querySelector(".gu-graph");
        if (!root || root.getAttribute("data-layout") === "done") return;
        if ([...document.querySelectorAll('[role="status"]')].some((el) => el.textContent?.includes(note))) seen.note = true;
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        const sigma = (window as any).__gu?.sigma;
        if (sigma && !counting) {
          counting = true;
          sigma.on("afterRender", () => void (root.getAttribute("data-layout") !== "done" && seen.renders++));
        }
      }).observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
    }, LAYOUT_NOTE);
    // Above 1,000 nodes the hold shows the layout note
    await page.goto(page_("theme=dark&nodes=1500&edges=3000"));
    // Once the layout is done, the graph shows at once and the note goes; the wait is about the hold, not how fast
    // the machine (software WebGL on CI) draws 1,500 nodes
    await expect(page.locator(".gu-graph-stage")).toHaveCSS("visibility", "visible", { timeout: 15_000 });
    await expect(page.locator(".gu-graph")).toHaveAttribute("data-layout", "done");
    await expect(page.getByText(LAYOUT_NOTE)).toHaveCount(0);
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const hold = await page.evaluate(() => (window as any).__hold);
    expect(hold.note, "the note showed").toBe(true);
    // The stage, hidden behind the note, is not drawn on any step of the layout; the final draw shows it
    expect(hold.renders).toBeLessThanOrEqual(2);
  });
});

test("a held layout is fitted to its final positions, as Fit to view fits them", async ({ page }, info) => {
  test.skip(info.project.name !== "phone", "the narrow stage showed it: the fit read the positions a frame early");
  await page.emulateMedia({ reducedMotion: "reduce" });
  // A few runs: the stale fit came on some runs only (4 of 20 in the review)
  for (let run = 0; run < 5; run++) {
    await page.goto(page_("theme=dark&nodes=60&edges=120&cap=1000"));
    await settled(page);
    const first = await camera(page);
    await page.getByRole("button", { name: "Fit to view" }).click();
    const fitted = await camera(page);
    for (const key of ["x", "y", "ratio"] as const) expect(Math.abs(first[key] - fitted[key]), `run ${run}: ${key}`).toBeLessThan(1e-3);
  }
});

test.describe("one renderer per view", () => {
  test.skip(({ viewport }) => (viewport?.width ?? 0) < 900, "desktop only");

  /**
   * Wraps Sigma's render, once per page: each draw then records, for its renderer, how many pixels of the canvas it
   * left drawn (read back in the same task, before the frame is shown), and a kill takes the renderer out.
   */
  async function probeDraws(page: Page) {
    await page.evaluate(() => {
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const w = window as any;
      let proto = Object.getPrototypeOf(w.__gu.sigma);
      while (!Object.prototype.hasOwnProperty.call(proto, "render")) proto = Object.getPrototypeOf(proto);
      if (proto.__probed) return;
      const { render, kill } = proto;
      const probe = document.createElement("canvas");
      probe.width = 288;
      probe.height = 180;
      const ctx = probe.getContext("2d", { willReadFrequently: true })!;
      w.__painted = new Map();
      proto.render = function (...args: unknown[]) {
        const out = render.apply(this, args);
        const canvas = this.getContainer().querySelector("canvas") as HTMLCanvasElement | null;
        let lit = 0;
        if (canvas && canvas.width > 0 && canvas.height > 0) {
          ctx.clearRect(0, 0, probe.width, probe.height);
          ctx.drawImage(canvas, 0, 0, probe.width, probe.height);
          const { data } = ctx.getImageData(0, 0, probe.width, probe.height);
          for (let i = 3; i < data.length; i += 4) if (data[i] > 0) lit++;
        }
        if (!this.__killed) w.__painted.set(this, lit);
        return out;
      };
      proto.kill = function (...args: unknown[]) {
        this.__killed = true;
        w.__painted.delete(this);
        return kill.apply(this, args);
      };
      proto.__probed = true;
    });
  }

  /** Draws the renderer on show again, and returns the pixels that draw left on its canvas. */
  const paintedAfter = (page: Page) =>
    page.evaluate(
      () =>
        new Promise<number>((done) => {
          // eslint-disable-next-line @typescript-eslint/no-explicit-any
          const sigma = (window as any).__gu.sigma;
          // afterRender fires inside render: the count is there once render has returned
          // eslint-disable-next-line @typescript-eslint/no-explicit-any
          sigma.once("afterRender", () => queueMicrotask(() => done((window as any).__painted.get(sigma) ?? 0)));
          sigma.refresh();
        }),
    );

  /**
   * Runs the demo's `edit` or `rerun` and counts the frames in which the stage showed no drawn graph: no live renderer
   * had drawn, its last draw left the canvas empty, or the layer it draws in was hidden or out of the page.
   */
  async function emptyFrames(page: Page, action: "edit" | "rerun") {
    await probeDraws(page);
    expect(await paintedAfter(page)).toBeGreaterThan(0);
    await page.evaluate(() => {
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const w = window as any;
      w.__empty = 0;
      w.__frames = 0;
      const tick = () => {
        w.__frames++;
        const shown = [...w.__painted].some(([sigma, lit]: [{ getContainer(): HTMLElement }, number]) => {
          const layer = sigma.getContainer();
          return lit > 0 && layer.isConnected && getComputedStyle(layer).visibility !== "hidden";
        });
        if (!shown) w.__empty++;
        if (w.__frames < 60) requestAnimationFrame(tick);
      };
      requestAnimationFrame(tick);
    });
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    await page.evaluate(([action, hub]) => (window as any).__gu[action](hub), [action, HUB]);
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    await page.waitForFunction(() => (window as any).__frames >= 60);
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    return page.evaluate(() => (window as any).__empty as number);
  }

  test("an edit and a new result never show an empty stage, and one renderer layer stays", async ({ page }) => {
    await page.goto(page_("theme=dark"));
    await settled(page);
    expect(await emptyFrames(page, "edit")).toBe(0);
    await settled(page);
    expect(await emptyFrames(page, "rerun")).toBe(0);
    await settled(page);
    // One renderer layer in the stage
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    expect(await page.evaluate(() => (window as any).__gu.sigma.getContainer().parentElement.children.length)).toBe(1);
  });

  test("a new result, an edit and a result after the running note keep the one Sigma and its canvas", async ({ page }) => {
    await page.goto(page_("theme=dark"));
    await settled(page);
    await markSigma(page);
    const canvas = await page.locator(".gu-graph-stage canvas").elementHandle();
    for (const action of ["rerun", "edit", "run"] as const) {
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const old = await page.evaluate((action) => ((window as any).__gu.graph.__guMark = action), action);
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      await page.evaluate(([action, hub]) => (window as any).__gu[action](hub), [action, HUB]);
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      await page.waitForFunction((mark) => (window as any).__gu.graph && (window as any).__gu.graph.__guMark !== mark, old);
      await settled(page);
      expect(await sigmaMark(page), action).toBe("first");
      expect(await canvas!.evaluate((el) => el.isConnected), action).toBe(true);
      expect(await page.locator(".gu-graph-stage canvas").count(), action).toBe(1);
    }
  });

  test("a lost WebGL context ends in a drawn graph: restored in place, or on a new renderer for the next result", async ({ page }) => {
    await page.goto(page_("theme=dark"));
    await settled(page);
    await probeDraws(page);
    await markSigma(page);
    expect(await paintedAfter(page)).toBeGreaterThan(0);
    const lose = (restore: boolean) =>
      page.evaluate(async (restore) => {
        const canvas = document.querySelector<HTMLCanvasElement>(".gu-graph-stage canvas")!;
        const ext = canvas.getContext("webgl2")!.getExtension("WEBGL_lose_context")!;
        const lost = new Promise((done) => canvas.addEventListener("webglcontextlost", done, { once: true }));
        ext.loseContext();
        await lost;
        if (!restore) return;
        // The loss is done with once its event's task is over
        await new Promise((done) => setTimeout(done, 0));
        const back = new Promise((done) => canvas.addEventListener("webglcontextrestored", done, { once: true }));
        ext.restoreContext();
        await back;
      }, restore);

    // A GPU reset the browser recovers from: Sigma takes the context back and draws the same graph
    await lose(true);
    expect(await sigmaMark(page)).toBe("first");
    expect(await paintedAfter(page)).toBeGreaterThan(0);

    // A context the browser does not give back: the next result starts a new renderer, which draws it
    await lose(false);
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    await page.evaluate(() => (window as any).__gu.rerun());
    await page.waitForFunction(() => {
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const { sigma } = (window as any).__gu;
      return !!sigma && sigma.__guMark === undefined;
    });
    await settled(page);
    expect(await paintedAfter(page)).toBeGreaterThan(0);
    expect(await page.locator(".gu-graph-stage canvas").count()).toBe(1);
  });
});
test.describe("the layout time limit", () => {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const stopped = (page: Page) => page.evaluate(() => (window as any).__gu.drawing().stopped);

  test("a tiny limit on a large graph gives a clean, finished drawing, and says how far it got", async ({ page }) => {
    // kosmeo's own preset does its full crossing work at every size: 1,000 nodes take far longer than 200 ms
    await page.goto(page_("theme=dark&nodes=1000&edges=3000&layout=kosmeo&cap=200"));
    await settled(page);
    const said = await stopped(page);
    expect(said.early).toBe(true);
    expect(said.fraction).toBeGreaterThan(0);
    expect(said.fraction).toBeLessThan(1);
    const pos = await positions(page);
    expect(pos).toHaveLength(1000);
    for (const [, x, y] of pos) expect(Number.isFinite(x) && Number.isFinite(y)).toBe(true);
    // Laid out, not left on the seed spiral: the nodes moved off their seeds
    expect(pos.filter(([, x, y], i) => Math.hypot(x - seedPosition(i).x, y - seedPosition(i).y) > 1e-6).length).toBeGreaterThan(900);
  });

  // A run nobody stops is kosmeo's run to its end, the same bytes every time for the same input. Two page loads are not
  // the same input here (the demo's layouts differ between loads, also before the limit), so each run is checked alone
  for (const [name, cap] of [
    ["under the default limit", ""],
    ["without a limit", "&cap=0"],
  ] as const) {
    test(`a small graph ${name} runs to its end, not stopped`, async ({ page }) => {
      await page.goto(page_(`theme=dark&nodes=60&edges=120&layout=kosmeo${cap}`));
      await settled(page);
      expect(await stopped(page)).toBeNull();
      const pos = await positions(page);
      for (const [, x, y] of pos) expect(Number.isFinite(x) && Number.isFinite(y)).toBe(true);
    });
  }
});

test.describe("the same page, laid out on every load", () => {
  // The worker steps kosmeo by the clock, so each load chunks the run differently: kosmeo gives the same bytes for any
  // step() chunking, so every load lays the graph out the same
  test("a graph lays out the same on every load", async ({ page }) => {
    const loads: Pos[][] = [];
    for (let i = 0; i < 4; i++) {
      await page.goto(page_("theme=dark&nodes=60&edges=120&layout=kosmeo"));
      await settled(page);
      loads.push(await positions(page));
    }
    for (const load of loads.slice(1)) expect(load).toEqual(loads[0]);
  });
});
