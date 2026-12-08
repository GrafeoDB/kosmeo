import { expect, test, type Page } from "@playwright/test";

// A graph swapped into the view that showed another, with no note between, as an app's quick runs swap one result
// after another into its one GraphView: the first fit puts every node where Fit puts it, after the graph before
// it settled and while that graph still lays out. 0.3.3's tests mounted each result fresh; this is the swap path

type Answer = "one" | "star" | "research";
const ORDER = { one: 1, star: 11, research: 0 };

/** Every node's place on the screen, by id, and the stage's size and the drawer's cover. */
const screen = (page: Page) =>
  page.evaluate(() => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const { graph, sigma } = (window as any).__gu;
    const root = document.querySelector<HTMLElement>(".gu-graph")!;
    const stage = document.querySelector<HTMLElement>(".gu-graph-stage")!;
    const cover = parseFloat(root.style.getPropertyValue("--gu-graph-cover")) || 0;
    const at: Record<string, { x: number; y: number }> = {};
    graph.forEachNode((id: string, a: { x: number; y: number }) => void (at[id] = sigma.graphToViewport({ x: a.x, y: a.y })));
    return { at, width: stage.clientWidth, height: stage.clientHeight, cover };
  });

/** Swaps `answer` into the view and waits until the view has that graph; whether the view's layout ran at the swap. */
async function show(page: Page, answer: Answer) {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  await page.waitForFunction(() => typeof (window as any).__gu?.show === "function");
  const running = await page.evaluate((answer) => {
    const layout = document.querySelector(".gu-graph")?.getAttribute("data-layout");
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    (window as any).__gu.show(answer);
    return layout === "running";
  }, answer);
  await page.waitForFunction(
    ({ answer, order }) => {
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const graph = (window as any).__gu?.graph;
      if (!graph) return false;
      return answer === "research" ? graph.order > 11 : graph.order === order && (answer !== "star" || graph.hasNode("star-hub"));
    },
    { answer, order: ORDER[answer] },
  );
  return running;
}

/** Waits until the view's layout is done and its camera fitted and still. */
async function settled(page: Page) {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  await page.waitForFunction(() => typeof (window as any).__gu?.settled === "function");
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  await page.evaluate(() => (window as any).__gu.settled());
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
}

/**
 * Drops every worker's done message until `__holdDone` is false: kosmeo stops when it converges, which the fixture can
 * do before a loaded machine gets from the page's load to the swap, however long the cap. The dropped message is the
 * replaced run's, which the view no longer reads.
 */
function holdDone() {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const w = window as any;
  w.__holdDone = true;
  const Base = window.Worker;
  window.Worker = class extends Base {
    constructor(...args: ConstructorParameters<typeof Worker>) {
      super(...args);
      // Registered before the view's own handlers, so they never see a dropped message
      this.addEventListener("message", (event) => {
        if (w.__holdDone && event.data?.done === true) event.stopImmediatePropagation();
      });
    }
  };
}

// `during`: the swap comes while the first graph's worker layout runs (its done message dropped until then); `sync`:
// both are laid out without a worker (circular), so the fit comes in the task that swapped the graph in
for (const [first, then, during, sync] of [
  ["research", "one", false, false],
  ["research", "one", true, false],
  ["one", "research", false, false],
  ["research", "star", false, false],
  ["research", "star", false, true],
] as const) {
  test(`a ${then} result swapped in after the ${first} one ${during ? "while it still lays out" : "settled"}${sync ? ", without a worker," : ""} is fitted as Fit fits it`, async ({
    page,
  }) => {
    // The worker layout, kosmeo's classic by default, above a folded drawer, with the legend and the tools
    if (during) await page.addInitScript(holdDone);
    await page.goto(`/?part=graph&legend=1&tools=1&cover=33${during ? "&cap=60000" : ""}${sync ? "&layout=circular" : ""}`);
    if (first !== "research") await show(page, first);
    if (during) await expect(page.locator(".gu-graph")).toHaveAttribute("data-layout", "running");
    else await settled(page);
    expect(await show(page, then), "the first graph still laid out at the swap").toBe(during);
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    if (during) await page.evaluate(() => void ((window as any).__holdDone = false));
    await settled(page);
    const before = await screen(page);
    await page.getByRole("button", { name: "Fit to view" }).click();
    await settled(page);
    const fit = await screen(page);
    const off = Math.max(...Object.keys(fit.at).map((id) => Math.hypot(before.at[id].x - fit.at[id].x, before.at[id].y - fit.at[id].y)));
    expect(off / fit.height, "from Fit's place, in stage heights").toBeLessThan(0.05);
    if (then === "one") {
      // Fit's place for one node: the middle of what shows above the drawer
      const p = Object.values(fit.at)[0];
      expect(Math.abs(p.x - fit.width / 2)).toBeLessThan(0.05 * fit.height);
      expect(Math.abs(p.y - (fit.height - fit.cover) / 2)).toBeLessThan(0.05 * fit.height);
    }
  });
}

test("the fit after a swap frames the graph without indexing it again", async ({ page }) => {
  await page.goto("/?part=graph");
  await settled(page);
  // How often Sigma indexes the graph from here on: each full refresh that runs clears its node indices first
  await page.evaluate(() => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const w = window as any;
    const { sigma } = w.__gu;
    const own = sigma.clearNodeIndices.bind(sigma);
    w.__indexed = 0;
    sigma.clearNodeIndices = () => {
      w.__indexed++;
      return own();
    };
  });
  await show(page, "one");
  await settled(page);
  // The swap's own indexing, and no other: the fit's draw framed what the swap indexed
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  expect(await page.evaluate(() => (window as any).__indexed)).toBe(1);
});
