import { expect, test, type Page } from "@playwright/test";
import { layoutQuality, type LayoutEdge, type PlacedNode } from "../../src/graph/layout-quality.js";

type Point = { x: number; y: number };

/** Wait until the renderer is up and the layout has stopped, with the last positions drawn. */
async function settled(page: Page) {
  await page.waitForFunction(() => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    return !!(window as any).__gu?.sigma && document.querySelector(".gu-graph")?.getAttribute("data-layout") === "done";
  });
  // The camera fitted and still: the fit after a kosmeo layout can still be easing once the layout is done
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  await page.evaluate(() => (window as any).__gu.settled());
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
}

/** The graph as drawn: every node at its stage pixel with its drawn radius, and every edge. */
function drawn(page: Page): Promise<{ nodes: PlacedNode[]; edges: LayoutEdge[] }> {
  return page.evaluate(() => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const { graph, sigma } = (window as any).__gu;
    const nodes = graph.mapNodes((id: string) => {
      const data = sigma.getNodeDisplayData(id);
      const at = sigma.framedGraphToViewport(data);
      return { id, x: at.x, y: at.y, r: sigma.scaleSize(data.size) };
    });
    const edges = graph.mapEdges((_id: string, _attrs: unknown, source: string, target: string) => ({ source, target }));
    return { nodes, edges };
  });
}

/** Every node's position in graph coordinates. */
function positions(page: Page): Promise<Record<string, Point>> {
  return page.evaluate(() => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const { graph } = (window as any).__gu;
    const out: Record<string, Point> = {};
    graph.forEachNode((id: string, { x, y }: Point) => (out[id] = { x, y }));
    return out;
  });
}

/** Calls a demo hook on window.__gu, then waits for the next graph to settle. */
async function update(page: Page, hook: "expand" | "edit", id: string) {
  const before = await page.evaluate(() => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const gu = (window as any).__gu;
    gu.previous = gu.graph;
    return gu.graph.order;
  });
  await page.evaluate(
    ([hook, id]) => {
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      (window as any).__gu[hook](id);
    },
    [hook, id] as const,
  );
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  await page.waitForFunction(() => (window as any).__gu.graph !== (window as any).__gu.previous);
  await settled(page);
  return before;
}

// Scored as drawn, in stage pixels. The limits sit just above what the layout scored when this spec moved to the kit,
// measured on the kit's demo (fixture: 49 crossings, no overlaps, 4 edges through a node on a desktop and 9 on a phone,
// whose fit draws the graph smaller to keep room for the captions; 300 nodes: 818 crossings, 16 overlaps, 235 edges
// through a node on a desktop), so a worse layout fails. The phone's 9 are 11 since `classic` runs on integers, which is
// this one graph's luck: over 400 copies of a graph its size the two are level. A phone is too small for 300 nodes to stay apart, so their
// overlaps and node hits count on a desktop only
const GRAPHS = [
  { name: "the fixture", params: "", crossings: 55, overlaps: 0, hits: 12 },
  { name: "a 300-node graph", params: "&nodes=300&edges=450", crossings: 870, overlaps: 25, hits: 260 },
];

for (const graph of GRAPHS) {
  test(`${graph.name} settles to a readable layout`, async ({ page }, info) => {
    await page.goto(`/?part=graph${graph.params}`);
    await settled(page);
    const { nodes, edges } = await drawn(page);
    const quality = layoutQuality(nodes, edges);
    expect(quality.crossings).toBeLessThanOrEqual(graph.crossings);
    if (graph.overlaps === 0 || info.project.name.startsWith("desktop")) {
      expect(quality.nodeOverlaps).toBeLessThanOrEqual(graph.overlaps);
      expect(quality.nodeHits).toBeLessThanOrEqual(graph.hits);
    }
  });
}

for (const theme of ["dark", "light"] as const) {
  test.describe(`graph placement ${theme}`, () => {
    // Under every layout kosmeo places the new nodes (place "new"): the default (kosmeo's classic) and a layout that runs
    // none
    for (const mode of ["", "&layout=circular"]) {
      test(`an expansion around a node leaves every node shown before where it was${mode ? ` (${mode.slice(1)})` : ""}`, async ({ page }) => {
        await page.goto(`/?part=graph&theme=${theme}${mode}`);
        await settled(page);
        const before = await positions(page);
        await update(page, "expand", "p01");
        const after = await positions(page);
        expect(Object.keys(after)).toHaveLength(Object.keys(before).length + 6);
        for (const [id, at] of Object.entries(before)) expect(after[id], id).toEqual(at);
        // The new nodes were laid out next to the node they joined: kosmeo puts them about 2 edge lengths out
        // (ENGINE_EDGE_LENGTH, 55; layout.ts is not importable here), where a run that ignored the anchor put them 9
        const hub = after.p01;
        for (const [id, at] of Object.entries(after)) {
          if (!(id in before)) expect(Math.hypot(at.x - hub.x, at.y - hub.y) / 55, id).toBeLessThan(3);
        }
      });
    }

    test("an edit shows without a layout: every node stays, the new one next to its neighbour", async ({ page }) => {
      await page.goto(`/?part=graph&theme=${theme}`);
      await settled(page);
      const before = await positions(page);
      await update(page, "edit", "p08");
      const after = await positions(page);
      for (const [id, at] of Object.entries(before)) expect(after[id], id).toEqual(at);
      const added = Object.keys(after).find((id) => !(id in before))!;
      expect(Math.hypot(after[added].x - after.p08.x, after[added].y - after.p08.y)).toBeLessThan(120);
    });

    test("an edit keeps the camera where the user left it, and every node where it was on screen", async ({ page }) => {
      await page.goto(`/?part=graph&theme=${theme}`);
      await settled(page);
      await page.evaluate(() => {
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        (window as any).__gu.sigma.getCamera().setState({ x: 0.42, y: 0.57, ratio: 0.6, angle: 0 });
      });
      await settled(page);
      const camera = () =>
        page.evaluate(() => {
          // eslint-disable-next-line @typescript-eslint/no-explicit-any
          return (window as any).__gu.sigma.getCamera().getState();
        });
      const onScreen = () =>
        page.evaluate(() => {
          // eslint-disable-next-line @typescript-eslint/no-explicit-any
          const { graph, sigma } = (window as any).__gu;
          const out: Record<string, Point> = {};
          graph.forEachNode((id: string, { x, y }: Point) => (out[id] = sigma.graphToViewport({ x, y })));
          return out;
        });
      const view = await camera();
      const before = await positions(page);
      const drawnBefore = await onScreen();
      await update(page, "edit", "p08");
      expect(await camera()).toEqual(view);
      const after = await positions(page);
      const drawnAfter = await onScreen();
      for (const [id, at] of Object.entries(before)) {
        expect(after[id], id).toEqual(at);
        expect(Math.abs(drawnAfter[id].x - drawnBefore[id].x), id).toBeLessThan(0.5);
        expect(Math.abs(drawnAfter[id].y - drawnBefore[id].y), id).toBeLessThan(0.5);
      }
    });

    test("the circular layout puts every node on one circle", async ({ page }) => {
      await page.goto(`/?part=graph&theme=${theme}&layout=circular`);
      await settled(page);
      const radii = Object.values(await positions(page)).map((p) => Math.hypot(p.x, p.y));
      for (const r of radii) expect(r).toBeCloseTo(radii[0], 3);
    });

    test("the random layout is the same on every load", async ({ page }) => {
      await page.goto(`/?part=graph&theme=${theme}&layout=random`);
      await settled(page);
      const first = await positions(page);
      await page.reload();
      await settled(page);
      expect(await positions(page)).toEqual(first);
    });
  });
}
