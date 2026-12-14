import { expect, test, type Page } from "@playwright/test";
import type { MultiDirectedGraph } from "graphology";

// The 2.5D view on the demo's fixture (&layers=Lab): kosmeo's classic hides every Lab on the lower layer, with a thin,
// solid derived relationship for the paths through each (a Lab joins its members)

/** Calls into the graph and its renderer as the demo hands them out. */
type Gu = {
  graph: MultiDirectedGraph;
  sigma: { getNodeState(id: string): { isRaised?: boolean } };
  screenOf(id: string): { x: number; y: number } | null;
  selected?: string | null;
};

function inGraph<T, A>(page: Page, fn: (gu: Gu, arg: A) => T, arg: A): Promise<T> {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  return page.evaluate(([source, a]) => new Function("gu", "arg", `return (${source})(gu, arg)`)((window as any).__gu, a), [
    fn.toString(),
    arg,
  ] as const) as Promise<T>;
}

test("the lower layer: faint cities, thin solid derived relationships, raised by a neighbour's selection, out of the pointer's way until then", async ({
  page,
}) => {
  await page.goto("/?part=graph&theme=dark&layout=classic&layers=Lab");
  await expect(page.locator(".gu-graph")).toHaveAttribute("data-layout", "done");
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  await page.evaluate(() => (window as any).__gu.settled());

  const facts = await inGraph(
    page,
    ({ graph }) => {
      const cities: string[] = graph.filterNodes((_id: string, a: { category?: string }) => a.category === "Lab");
      const derived: string[] = graph.filterEdges((_e: string, a: { derived?: boolean }) => a.derived === true);
      return {
        cities,
        background: cities.every((c) => graph.getNodeAttribute(c, "background") === true),
        derived: derived.length,
        // Drawn narrower than a plain relationship (the renderer draws `edgeWidth`, 1 px when a plain one has none)
        thin: derived.every((e) => {
          const plain = graph.findEdge((_p: string, a: { derived?: boolean }) => a.derived !== true);
          const width = (plain === undefined ? undefined : graph.getEdgeAttribute(plain, "edgeWidth")) ?? 1;
          return graph.getEdgeAttribute(e, "edgeWidth") < width && graph.getEdgeAttribute(e, "dashGap") === undefined;
        }),
      };
    },
    null,
  );
  expect(facts.cities.length).toBeGreaterThan(0);
  expect(facts.background).toBe(true);
  expect(facts.derived).toBeGreaterThan(0);
  expect(facts.thin).toBe(true);

  // The legend marks the lowered type
  await expect(page.locator('.gu-legend li[data-lowered="true"]')).toContainText("Lab");
  await expect(page.locator('.gu-legend li[data-lowered="true"]')).toContainText("lower layer");

  // The fit frames the upper layer: each of its nodes is on the stage
  const box = (await page.locator(".gu-graph-stage").boundingBox())!;
  const offStage = await inGraph(
    page,
    ({ graph, screenOf }, b) =>
      graph
        .filterNodes((_id: string, a: { background?: boolean }) => !a.background)
        .filter((id: string) => {
          const at = screenOf(id);
          return !at || at.x < b.x || at.x > b.x + b.width || at.y < b.y || at.y > b.y + b.height;
        }),
    box,
  );
  expect(offStage).toEqual([]);

  // A click on a city does not select it: it is not there for the pointer (a relationship drawn across it can be). The
  // fit frames only the upper layer, so the city clicked is one on the stage
  const onStage = await inGraph(
    page,
    ({ screenOf }, { ids, b }) =>
      ids.map((id: string) => [id, screenOf(id)] as const).find(([, at]) => at && at.x > b.x && at.x < b.x + b.width && at.y > b.y && at.y < b.y + b.height),
    { ids: facts.cities, b: box },
  );
  if (!onStage) throw new Error("no city on the stage");
  const [city, cityAt] = onStage as [string, { x: number; y: number }];
  await page.mouse.click(cityAt.x, cityAt.y);
  expect(await inGraph(page, ({ selected }) => selected ?? null, null)).not.toBe(city);

  // Selecting a neighbour on the upper layer raises the city
  const neighbour = await inGraph(page, ({ graph }, id) => graph.neighbors(id).find((n: string) => graph.getNodeAttribute(n, "category") !== "Lab"), city);
  if (neighbour === undefined) throw new Error(`${city} has no neighbour on the upper layer`);
  const neighbourAt = (await inGraph(page, ({ screenOf }, id) => screenOf(id), neighbour))!;
  // Past the double-click window, so this is a click of its own
  await page.waitForTimeout(800);
  await page.mouse.click(neighbourAt.x, neighbourAt.y);
  await expect.poll(() => inGraph(page, ({ selected }) => selected ?? null, null)).toBe(neighbour);
  expect(await inGraph(page, ({ sigma }, id) => sigma.getNodeState(id).isRaised === true, city)).toBe(true);
});

test("two types on the lower layer: the legend marks both, and every node of them is behind", async ({ page }) => {
  await page.goto("/?part=graph&theme=dark&layout=classic&layers=Lab,Topic");
  await expect(page.locator(".gu-graph")).toHaveAttribute("data-layout", "done");
  await expect(page.locator('.gu-legend li[data-lowered="true"] .gu-legend-name')).toHaveText(["Topic", "Lab"]);
  const behind = await inGraph(
    page,
    ({ graph }) =>
      [
        ...new Set(
          graph.filterNodes((_id: string, a: { background?: boolean }) => a.background === true).map((id) => graph.getNodeAttribute(id, "category") as string),
        ),
      ].sort(),
    null,
  );
  expect(behind).toEqual(["Lab", "Topic"]);
});
