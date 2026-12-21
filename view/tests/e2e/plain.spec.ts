import { expect, test, type Page } from "@playwright/test";

// A plain graph: nodes by id alone and edges by their ends alone, with no labels, properties, edge ids or types
test("a plain graph of ids and ends draws, and its layout finishes", async ({ page }) => {
  await page.goto("/?part=plain");
  await expect(page.locator(".gu-graph")).toHaveAttribute("data-layout", "done", { timeout: 30_000 });
  await expect(page.locator(".gu-graph canvas").first()).toBeVisible();
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  expect(await page.evaluate(() => (window as any).__gu.graph.order)).toBe(12);
});

// What the dev server serves for the 3D module and for three (Vite prebundles three under .vite/deps)
const THREE_D = /\/graph3d\/scene3d\.ts$|\/three(\.module)?(\.min)?\.js$|\/deps\/three[^/]*\.js$/;

/** The 3D module's and three's requests a page makes until its view has laid out. */
async function requested(page: Page, path: string, view: string): Promise<string[]> {
  const paths: string[] = [];
  page.on("request", (request) => paths.push(new URL(request.url()).pathname));
  await page.goto(path);
  await expect(page.locator(view)).toHaveAttribute("data-layout", "done", { timeout: 30_000 });
  return paths.filter((p) => THREE_D.test(p));
}

// The size check counts 3D apart from what a 2D app loads; this is the claim it rests on
test("a 2D page requests no 3D module and no three", async ({ page }) => {
  expect(await requested(page, "/?part=plain", ".gu-graph")).toEqual([]);
});

test("a 3D page requests both, so the pattern above is the right one", async ({ page }) => {
  const paths = await requested(page, "/?part=graph3d", ".gu-graph3d");
  expect(paths.some((p) => p.endsWith("/graph3d/scene3d.ts"))).toBe(true);
  expect(paths.some((p) => /three/.test(p))).toBe(true);
});
