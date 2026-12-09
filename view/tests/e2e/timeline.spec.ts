/* eslint-disable @typescript-eslint/no-explicit-any -- the demo's window.__gu hooks */
import { expect, test, type Page } from "@playwright/test";

// The timeline under the stage, on ?part=timeline over the dated research graph: papers and their CITES and
// PUBLISHED_IN carry `published`, from 2015 to 2024, one bin a year
async function open(page: Page, query = "") {
  await page.goto(`/?part=timeline${query}`);
  await page.waitForFunction(() => !!(window as any).__gu?.sigma && document.querySelector(".gu-graph")?.getAttribute("data-layout") === "done");
  await page.evaluate(() => (window as any).__gu.settled());
  await page.evaluate(() => document.fonts.ready);
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
}

const handles = (page: Page) => page.locator(".gu-timeline [role=slider]");
const dates = (page: Page) => handles(page).evaluateAll((all) => all.map((h) => h.getAttribute("aria-valuetext")));
const count = (page: Page) => page.locator(".gu-timeline-count");
const nodeState = (page: Page, id: string) =>
  page.evaluate((id) => (({ isFaded, isHidden }) => ({ isFaded, isHidden }))((window as any).__gu.sigma.getNodeState(id)), id);

for (const theme of ["dark", "light"] as const) {
  for (const mode of ["window", "cumulative"] as const) {
    test(`timeline ${mode} ${theme} screenshot`, async ({ page }, info) => {
      await open(page, `&theme=${theme}&mode=${mode}&from=2017&to=2021`);
      await expect(count(page)).toHaveText(mode === "window" ? "40 of 48 nodes" : "42 of 48 nodes");
      await page.mouse.move(0, 0);
      await expect(page).toHaveScreenshot(`timeline-${mode}-${theme}-${info.project.name}.png`);
    });
  }
}

test("the legend counts what the range shows of each type it cuts into", async ({ page }) => {
  await open(page, "&from=2017&to=2021");
  // A phone starts with the legend folded
  const fold = page.getByRole("button", { name: "Legend" });
  if ((await fold.count()) > 0 && (await fold.getAttribute("aria-expanded")) === "false") await fold.click();
  const row = (name: string) => page.locator(".gu-legend li", { has: page.locator(".gu-legend-name", { hasText: name }) }).locator(".gu-legend-count");
  // The papers are dated, 6 of the 14 in the range; the people are undated, all shown
  await expect(row("Paper")).toHaveText("6 of 14");
  await expect(row("Person")).toHaveText("17");
});

test("the range fades what it leaves out, or hides it; undated nodes stay", async ({ page }) => {
  await open(page, "&from=2017&to=2021");
  // w09 was published in 2015, w01 in 2018; p01 is a person, undated
  expect(await nodeState(page, "w09")).toEqual({ isFaded: true, isHidden: false });
  expect(await nodeState(page, "w01")).toEqual({ isFaded: false, isHidden: false });
  expect(await nodeState(page, "p01")).toEqual({ isFaded: false, isHidden: false });
  await open(page, "&from=2017&to=2021&outside=hide");
  expect((await nodeState(page, "w09")).isHidden).toBe(true);
  await open(page, "&from=2017&to=2021&undated=hide");
  await expect(count(page)).toHaveText("6 of 48 nodes");
});

test("the arrow keys move the focused handle, Home and End take it to its end, Shift moves the range", async ({ page }) => {
  await open(page, "&from=2017&to=2021");
  expect(await dates(page)).toEqual(["2017", "2020"]);
  await expect(handles(page).first()).toHaveAccessibleName("From");
  await expect(handles(page).last()).toHaveAccessibleName("To");
  await handles(page).first().focus();
  await page.keyboard.press("ArrowRight");
  expect(await dates(page)).toEqual(["2018", "2020"]);
  await page.keyboard.press("Shift+ArrowRight");
  expect(await dates(page)).toEqual(["2019", "2021"]);
  await handles(page).last().focus();
  await page.keyboard.press("End");
  expect(await dates(page)).toEqual(["2019", "2024"]);
  await handles(page).first().focus();
  await page.keyboard.press("Home");
  expect(await dates(page)).toEqual(["2015", "2024"]);
  // The count is a live region, and says what the range shows
  await expect(count(page)).toHaveAttribute("role", "status");
  await expect(count(page)).toHaveText("48 of 48 nodes");
  // A handle stops at the other one: From's End meets To and goes no further
  await page.keyboard.press("End");
  expect(await dates(page)).toEqual(["2024", "2024"]);
  await expect(count(page)).toHaveText("35 of 48 nodes");
});

test("the path searches only what the range shows", async ({ page }) => {
  const note = page.locator(".gu-graph-path-note").first();
  await open(page, "&select=p01,p08");
  await expect(note).toContainText("3 hops from Ines Moreau to Pavel Novak");
  // Dragging nodes through a running layout (w07, 2023) is out of 2017 to 2020: the path goes round it
  await open(page, "&select=p01,p08&from=2017&to=2021");
  await expect(note).toContainText("4 hops from Ines Moreau to Pavel Novak");
});

test("play steps the range a bin at a time under reduced motion, and stops at the end", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await open(page, "&from=2021&to=2024");
  const play = page.getByRole("button", { name: "Play" });
  await play.click();
  await expect(page.getByRole("button", { name: "Pause" })).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator(".gu-timeline-range")).toHaveText("2022 to 2024");
  await expect(page.getByRole("button", { name: "Play" })).toHaveAttribute("aria-pressed", "false");
});

test("play from the whole span grows the range from the first year", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await open(page);
  await page.getByRole("button", { name: "Play" }).click();
  await expect(page.locator(".gu-timeline-range")).toHaveText("2015 to 2016");
  await page.getByRole("button", { name: "Pause" }).click();
});
