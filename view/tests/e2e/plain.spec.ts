import { expect, test } from "@playwright/test";

// A plain graph: nodes by id alone and edges by their ends alone, with no labels, properties, edge ids or types
test("a plain graph of ids and ends draws, and its layout finishes", async ({ page }) => {
  await page.goto("/?part=plain");
  await expect(page.locator(".gu-graph")).toHaveAttribute("data-layout", "done", { timeout: 30_000 });
  await expect(page.locator(".gu-graph canvas").first()).toBeVisible();
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  expect(await page.evaluate(() => (window as any).__gu.graph.order)).toBe(12);
});
