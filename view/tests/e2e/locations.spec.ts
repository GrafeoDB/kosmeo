import { expect, test, type Page } from "@playwright/test";

// ?part=cities: nodes drawn at their location, on the map and the globe (demo/cities.tsx)

type Spot = { x: number; y: number };

/** Wait until the map is drawn, its layout done and the camera fitted and still. */
async function onMap(page: Page, params = "") {
  await page.goto(`/?part=cities&${params}`);
  await page.waitForFunction(() => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    return !!(window as any).__gu?.sigma && document.querySelector(".gu-graph")?.getAttribute("data-layout") === "done";
  });
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  await page.evaluate(() => (window as any).__gu.settled());
  await page.evaluate(() => document.fonts.ready);
}

/** Wait until the globe is drawn and its camera and density have come to rest. */
async function onGlobe(page: Page, params = "") {
  await page.goto(`/?part=cities&view=3d&${params}`);
  await page.waitForFunction(() => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    return !!(window as any).__gu?.three && document.querySelector(".gu-graph3d")?.getAttribute("data-layout") === "done";
  });
  await page.evaluate(() => document.fonts.ready);
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const read = () => page.evaluate(() => JSON.stringify([(window as any).__gu.three.camera(), (window as any).__gu.three.drawing()]));
  await expect
    .poll(async () => {
      const before = await read();
      await page.waitForTimeout(500);
      return before === (await read());
    })
    .toBe(true);
}

/** A node's place in the graph and on the page. */
function placeOf(page: Page, id: string): Promise<{ graph: Spot; page: Spot }> {
  return page.evaluate((node) => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const { graph, screenOf } = (window as any).__gu;
    const { x, y } = graph.getNodeAttributes(node);
    return { graph: { x, y }, page: screenOf(node) };
  }, id);
}

async function dragNode(page: Page, id: string) {
  const { page: from } = await placeOf(page, id);
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  for (let step = 1; step <= 5; step++) await page.mouse.move(from.x + 12 * step, from.y + 8 * step);
  await page.mouse.up();
}

test("a drag moves a node without a location, and never one with a location", async ({ page }) => {
  await onMap(page);
  const [berlin, gus] = [await placeOf(page, "Berlin"), await placeOf(page, "Gus")];

  await dragNode(page, "Gus");
  await dragNode(page, "Berlin");

  expect((await placeOf(page, "Berlin")).graph).toEqual(berlin.graph);
  expect((await placeOf(page, "Gus")).graph).not.toEqual(gus.graph);
});

test("the grid is drawn over one city, and goes when the map does", async ({ page }) => {
  await onMap(page, "graph=cafes");
  await expect(page.locator(".gu-graph-map path")).toHaveAttribute("d", /^M/);

  await page.getByLabel("On the map").uncheck();

  await expect(page.locator(".gu-graph-map")).toHaveCount(0);
});

test("the selection stays from the map to the globe", async ({ page }) => {
  await onMap(page, "graph=cities");
  const { page: paris } = await placeOf(page, "Paris");
  await page.mouse.click(paris.x, paris.y);

  await page.getByRole("radio", { name: "3D", exact: true }).click();

  await expect(page.locator(".gu-graph3d-labels [data-selected]").filter({ hasText: "Paris" }).first()).toBeAttached();
});

for (const theme of ["dark", "light"] as const) {
  test(`people around the cities they know, on the map ${theme} screenshot`, async ({ page }, info) => {
    await onMap(page, `theme=${theme}`);
    await expect(page).toHaveScreenshot(`locations-map-${theme}-${info.project.name}.png`);
  });

  test(`cities around the Earth, on the map and the globe ${theme} screenshot`, async ({ page }, info) => {
    await onMap(page, `graph=world&theme=${theme}`);
    await expect(page).toHaveScreenshot(`locations-world-${theme}-${info.project.name}.png`);
    await onGlobe(page, `graph=world&theme=${theme}`);
    await expect(page).toHaveScreenshot(`locations-globe-${theme}-${info.project.name}.png`);
  });
}
