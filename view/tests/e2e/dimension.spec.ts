import { expect, test, type Page } from "@playwright/test";
import { research } from "../fixtures/research.js";

// ?dimension= puts the app's graph on GraphStage, with the 2D | 2.5D | 3D switch in its tools
const stage = (params: string, theme = "dark") => `/?part=graph&theme=${theme}&${params}`;

/** Wait until the 2D view is up, its layout has stopped and the camera is still. */
async function settled2d(page: Page) {
  await page.waitForFunction(() => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    return !!(window as any).__gu?.sigma && document.querySelector(".gu-graph")?.getAttribute("data-layout") === "done";
  });
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  await page.evaluate(() => (window as any).__gu.settled());
  await page.evaluate(() => document.fonts.ready);
}

const settled3d = (page: Page) => expect(page.locator(".gu-graph3d")).toHaveAttribute("data-layout", "done", { timeout: 15_000 });

test("the switch is one tab stop, arrow keys move the dimension, and focus stays on it from 2D views to 3D", async ({ page }) => {
  await page.goto(stage("dimension=2d&layout=classic"));
  await settled2d(page);
  const two = page.getByRole("radio", { name: "2D", exact: true });
  await two.focus();
  // One tab stop: the next Tab leaves the switch
  await page.keyboard.press("Tab");
  await expect(page.getByRole("radiogroup", { name: "Dimension" }).locator(":focus")).toHaveCount(0);
  await two.focus();
  await page.keyboard.press("ArrowRight");
  await expect(page.getByRole("radio", { name: "2.5D" })).toBeChecked();
  await expect(page.getByRole("radio", { name: "2.5D" })).toBeFocused();
  await expect.poll(() => new URL(page.url()).searchParams.get("dimension")).toBe("2.5d");
  await page.keyboard.press("ArrowRight");
  await settled3d(page);
  await expect(page.getByRole("radio", { name: "3D" })).toBeFocused();
  await page.keyboard.press("ArrowLeft");
  await expect(page.getByRole("radio", { name: "2.5D" })).toBeFocused();
  await expect(page.locator(".gu-graph")).toBeVisible();
});

test("tree in 2D is cone in 3D, laid out by kosmeo without a fallback", async ({ page }) => {
  await page.goto(stage("dimension=2d&layout=tree"));
  await settled2d(page);
  await page.getByRole("radio", { name: "3D" }).click();
  await settled3d(page);
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const drawing = await page.evaluate(() => (window as any).__gu.three.drawing());
  expect(drawing.fellBack).toBeUndefined();
  await expect(page.getByText(/force engine/)).toHaveCount(0);
  // Off in 3D until picked
  await expect(page.getByRole("button", { name: "Hide: off" })).toBeEnabled();
});

test("a node type hidden in 3D goes behind the rest, and auto says what it hid", async ({ page }) => {
  const labs = research.nodes.filter((n) => n.labels[0] === "Lab").map((n) => n.id);
  expect(labs.length).toBeGreaterThan(0);
  await page.goto(stage("dimension=3d&layout=classic"));
  await settled3d(page);
  await page.getByRole("button", { name: "Hide: off" }).click();
  await page.getByRole("menuitem", { name: "Lab" }).click();
  await expect(page.getByRole("button", { name: "Hide: Lab" })).toBeVisible();
  await settled3d(page);
  // The camera looks along -z: every Lab node lies further along it than every other node
  await expect
    .poll(async () => {
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const positions: [string, number[]][] = await page.evaluate(() => [...(window as any).__gu.three.positions()]);
      const z = (inside: boolean) => positions.filter(([id]) => labs.includes(id) === inside).map(([, p]) => p[2]);
      return Math.max(...z(true)) < Math.min(...z(false));
    })
    .toBe(true);
  await page.getByRole("button", { name: "Hide: Lab" }).click();
  await page.getByRole("menuitem", { name: /^auto/ }).click();
  await expect(page.getByRole("button", { name: /^Hide: auto, / })).toBeVisible();
});

test("2.5D starts from auto, which hides a type on the fixture", async ({ page }) => {
  await page.goto(stage("dimension=2.5d&layout=classic"));
  await settled2d(page);
  await expect(page.getByRole("button", { name: /^Hide: auto, / })).toBeVisible();
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const lowered = await page.evaluate(() => (window as any).__gu.graph.filterEdges((_: string, a: { background?: boolean }) => a.background === true).length);
  expect(lowered).toBeGreaterThan(0);
});

for (const theme of ["dark", "light"]) {
  test(`the switch and the hide control, ${theme}`, async ({ page }, info) => {
    await page.emulateMedia({ colorScheme: theme as "dark" | "light", reducedMotion: "reduce" });
    await page.goto(stage("dimension=2.5d&layout=classic", theme));
    await settled2d(page);
    await expect(page.getByRole("button", { name: /^Hide: auto, / })).toBeVisible();
    await expect(page.locator(".gu-graph-tools")).toHaveScreenshot(`dimension-switch-${theme}-${info.project.name}.png`);
  });
}

// kosmeo's force and energy presets run in 3D as their own algorithm with a third coordinate, not by the view's own
// 3D layout: no fallback, and the nodes use the depth
for (const layout of ["kosmeo", "stress", "springs"]) {
  test(`${layout} lays out in 3D with kosmeo, without a fallback, and uses the depth`, async ({ page }) => {
    await page.goto(stage(`dimension=3d&layout=${layout}`));
    await settled3d(page);
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    expect((await page.evaluate(() => (window as any).__gu.three.drawing())).fellBack).toBeUndefined();
    await expect(page.getByText(/force engine/)).toHaveCount(0);
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const at: [number, number, number][] = await page.evaluate(() => [...(window as any).__gu.three.positions().values()]);
    const range = (d: number) => Math.max(...at.map((p) => p[d])) - Math.min(...at.map((p) => p[d]));
    expect(range(2)).toBeGreaterThan(0.2 * Math.max(range(0), range(1)));
  });
}
