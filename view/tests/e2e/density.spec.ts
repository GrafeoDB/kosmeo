import { expect, test } from "@playwright/test";

// A 9,001-node graph. Its wait is not the layout's: kosmeo lays this graph out in under a second, within the time limit.
// Building the graph and drawing its 36,004 edges run on the main thread, before and after the layout, and no limit
// bounds them: in software WebGL on a CI runner's desktop stage they took over 40 s
const DRAWN_WAIT = 120_000;
test.describe.configure({ timeout: DRAWN_WAIT + 30_000 });

// Above 20,000 edges the density hides the edges on move, a Sigma setting whose change clears Sigma's indices until it
// draws again: the density's own writes come before it, where they threw "node can't be repaint" on every 9,001-node view
test("the density draws a 9,001-node graph without an error: faint edges, small nodes, edges hidden on move", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto("/?part=graph&theme=dark&nodes=9001&edges=36004&gen=communities&layout=classic");
  await expect(page.locator(".gu-graph")).toHaveAttribute("data-layout", "done", { timeout: DRAWN_WAIT });
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  await page.evaluate(() => (window as any).__gu.settled());
  // The measure runs once the drawing has been still for a moment
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  await expect.poll(() => page.evaluate(() => (window as any).__gu.drawing().edgesOnMove), { timeout: 10_000 }).toBe("hidden");
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const drawing = await page.evaluate(() => (window as any).__gu.drawing());
  expect(drawing.edgeAlpha).toBeLessThan(0.2);
  expect(drawing.nodeScale).toBeLessThan(1);
  await page.waitForTimeout(500);
  expect(errors).toEqual([]);
});
