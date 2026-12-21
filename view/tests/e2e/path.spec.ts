/* eslint-disable @typescript-eslint/no-explicit-any -- the demo's window.__gu hooks */
import { expect, test, type Page } from "@playwright/test";

// The path between nodes selected one by one, on ?part=path: p01 (Ines Moreau) first, the second node from &to=
async function open(page: Page, query = "") {
  await page.goto(`/?part=path${query}`);
  await page.waitForFunction(() => !!(window as any).__gu?.sigma && document.querySelector(".gu-graph")?.getAttribute("data-layout") === "done");
  await page.evaluate(() => (window as any).__gu.settled());
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
}

const note = (page: Page) => page.locator(".gu-graph-path-note").first();
const badge = (page: Page, id: string) => page.locator(`.gu-graph-badge[data-node="${id}"]`);
const states = (page: Page, ids: string[]) =>
  page.evaluate(
    (ids) => ids.map((id) => (({ isMatched, isFaded, isDimmed }) => ({ isMatched, isFaded, isDimmed }))((window as any).__gu.sigma.getNodeState(id))),
    ids,
  );

test("four hops: the path lit, the rest faded, start and the hops on the selected nodes, and the path said", async ({ page }) => {
  await open(page);
  await expect(note(page)).toHaveText(
    "4 hops from Ines Moreau to Iris Kaplan Path: Ines Moreau, Stress layouts for large graphs, Graph layout, Incremental layout for streaming graphs, Iris Kaplan.",
  );
  await expect(badge(page, "p01")).toHaveText("start");
  await expect(badge(page, "p17")).toHaveText("4 hops");
  await expect(badge(page, "p01")).toBeVisible();
  await expect(badge(page, "p17")).toBeVisible();
  // t01 (Graph layout), the middle, is two hops from both selected nodes and drawn lit with them
  expect(await states(page, ["p01", "t01", "p17", "j02"])).toEqual([
    { isMatched: true, isFaded: false, isDimmed: false },
    { isMatched: true, isFaded: false, isDimmed: false },
    { isMatched: true, isFaded: false, isDimmed: false },
    { isMatched: false, isFaded: true, isDimmed: true },
  ]);
});

test("three selected: a leg each, in selection order", async ({ page }) => {
  await open(page, "&via=j02");
  await expect(note(page)).toContainText("3 hops from Ines Moreau to Visual Computing Review; 4 hops from Visual Computing Review to Iris Kaplan");
  await expect(badge(page, "j02")).toHaveText("3 hops");
  await expect(badge(page, "p17")).toHaveText("4 hops");
});

test("not connected in the loaded graph, then not connected at all when the database says so", async ({ page }) => {
  await open(page, "&to=t08&answer=none");
  await expect(note(page)).toHaveText("Ines Moreau and Hypergraph drawing are not connected in the loaded graph");
  await expect(badge(page, "t08")).toHaveText("no path");
  await page.getByRole("button", { name: "Find in the database" }).click();
  await expect(page.locator(".gu-graph-note")).toContainText("Asking the database…");
  await expect(note(page)).toHaveText("Ines Moreau and Hypergraph drawing are not connected");
  await expect(page.getByRole("button", { name: "Find in the database" })).toHaveCount(0);
  expect(await page.evaluate(() => (window as any).__gu.events)).toEqual([{ findPath: ["p01", "t08"], directed: false }]);
});

test("the database's answer and its failure are said, the loaded path stays", async ({ page }) => {
  await open(page);
  await page.getByRole("button", { name: "Find in the database" }).click();
  await expect(note(page)).toHaveText(/^4 hops, also in the database/);
  await open(page, "&answer=fail");
  await page.getByRole("button", { name: "Find in the database" }).click();
  await expect(page.locator(".gu-graph-note")).toContainText("The database could not be asked: the database is offline.");
  await expect(note(page)).toHaveText(/^4 hops from Ines Moreau to Iris Kaplan/);
});

test("the badges follow their nodes through a pan", async ({ page }) => {
  await open(page);
  const where = () =>
    page.evaluate(() => {
      const node = (window as any).__gu.screenOf("p01");
      const box = document.querySelector('.gu-graph-badge[data-node="p01"]')!.getBoundingClientRect();
      return { node, badge: { x: box.left + box.width / 2, y: box.bottom } };
    });
  const before = await where();
  // A small pan, so the node stays on the phone's stage; measured once Sigma has drawn it
  await page.evaluate(() => {
    const camera = (window as any).__gu.sigma.getCamera();
    camera.setState({ ...camera.getState(), x: camera.getState().x + 0.03, y: camera.getState().y - 0.02 });
    return new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
  });
  const after = await where();
  expect(Math.hypot(after.node.x - before.node.x, after.node.y - before.node.y)).toBeGreaterThan(5);
  // The badge moved with its node, to the pixel
  expect(Math.abs(after.badge.x - after.node.x - (before.badge.x - before.node.x))).toBeLessThan(1);
  expect(Math.abs(after.badge.y - after.node.y - (before.badge.y - before.node.y))).toBeLessThan(1);
});

test("P and Shift+P walk the path node by node", async ({ page }) => {
  await open(page);
  const canvas = page.getByRole("group", { name: "Graph canvas" });
  await canvas.focus();
  const status = page.getByRole("status", { name: "Graph cursor" });
  await page.keyboard.press("p");
  await expect(status).toContainText("Ines Moreau");
  await page.keyboard.press("p");
  await expect(status).toContainText("Stress layouts for large graphs");
  await page.keyboard.press("Shift+P");
  await expect(status).toContainText("Ines Moreau");
  await page.keyboard.press("Shift+P");
  await expect(status).toContainText("Iris Kaplan");
});

test("a box selection draws no path", async ({ page }) => {
  await open(page);
  await expect(badge(page, "p01")).toBeVisible();
  // Two corners on the bare stage, 40px from every node, around most of the graph
  const corners = await page.evaluate(() => {
    const { graph, screenOf } = (window as any).__gu;
    const at: { x: number; y: number }[] = graph.nodes().map((id: string) => screenOf(id));
    const bare = (x: number, y: number) => at.every((p) => Math.hypot(p.x - x, p.y - y) > 40);
    const stage = document.querySelector(".gu-graph-stage")!.getBoundingClientRect();
    const find = (fx: number, fy: number) => {
      for (let r = 0; r < 200; r += 10)
        for (const [dx, dy] of [
          [r, 0],
          [0, r],
          [-r, 0],
          [0, -r],
        ]) {
          const [x, y] = [stage.left + stage.width * fx + dx, stage.top + stage.height * fy + dy];
          if (bare(x, y)) return { x, y };
        }
      return null;
    };
    return [find(0.3, 0.35), find(0.7, 0.75)];
  });
  expect(corners[0] && corners[1]).toBeTruthy();
  await page.keyboard.down("Shift");
  await page.mouse.move(corners[0]!.x, corners[0]!.y);
  await page.mouse.down();
  await page.mouse.move(corners[1]!.x, corners[1]!.y, { steps: 8 });
  await page.mouse.up();
  await page.keyboard.up("Shift");
  await expect(page.locator(".gu-graph-badge")).toHaveCount(0);
  await expect(page.locator(".gu-graph-path-note")).toHaveCount(0);
});

/** ?part=path in 3D, laid out, the camera still and the drawing measured: the same frame on every run under reduced motion. */
async function open3d(page: Page, query = "") {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(`/?part=path&dimension=3d${query}`);
  await page.waitForFunction(() => !!(window as any).__gu?.three && document.querySelector(".gu-graph3d")?.getAttribute("data-layout") === "done");
  await page.evaluate(() => document.fonts.ready);
  const read = () => page.evaluate(() => JSON.stringify([(window as any).__gu.three.camera(), (window as any).__gu.three.drawing()]));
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

test("in 3D: the path lit, start and the hops on the selected nodes, the path said, and P and Shift+P walk it", async ({ page }) => {
  await open3d(page);
  await expect(note(page)).toHaveText(
    "4 hops from Ines Moreau to Iris Kaplan Path: Ines Moreau, Stress layouts for large graphs, Graph layout, Incremental layout for streaming graphs, Iris Kaplan.",
  );
  await expect(badge(page, "p01")).toHaveText("start");
  await expect(badge(page, "p17")).toHaveText("4 hops");
  await expect(badge(page, "p01")).toBeVisible();
  await expect(badge(page, "p17")).toBeVisible();
  await expect(page.getByRole("button", { name: "Find in the database" })).toBeVisible();
  const stage = page.getByRole("region", { name: "3D graph" });
  await stage.focus();
  const status = page.getByRole("status", { name: "Graph cursor" });
  await page.keyboard.press("p");
  await expect(status).toContainText("Ines Moreau");
  await page.keyboard.press("p");
  await expect(status).toContainText("Stress layouts for large graphs");
  await page.keyboard.press("Shift+P");
  await page.keyboard.press("Shift+P");
  await expect(status).toContainText("Iris Kaplan");
});

for (const theme of ["dark", "light"] as const) {
  test(`the path in 3D ${theme} screenshot`, async ({ page }, info) => {
    await open3d(page, `&theme=${theme}`);
    await page.mouse.move(0, 0);
    await expect(page).toHaveScreenshot(`path-3d-${theme}-${info.project.name}.png`);
  });
}
