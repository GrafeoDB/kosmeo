import axe, { type AxeResults } from "axe-core";
import { expect, test, type Page } from "@playwright/test";

// axe-core over the DOM around the canvas: WCAG 2.2 A and AA, each state in dark and light. It can't see inside a canvas

const PRESETS = ["kosmeo", "neutral", "high-contrast", "colour-blind", "print"];

/** The gaps known, as "rule: where": the legend's swatches are 20px and its rows 22px apart, under WCAG 2.5.8's 24px. */
const LEGEND = ["target-size: .gu-legend"];

/** What axe finds on the page: each rule that fails, with the float it fails in, or the element where it is in none. */
async function scan(page: Page): Promise<string[]> {
  await page.evaluate(axe.source);
  return page.evaluate(async () => {
    const { axe } = window as unknown as { axe: { run(options: object): Promise<AxeResults> } };
    const { violations } = await axe.run({ runOnly: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] });
    const found = violations.flatMap(({ id, nodes }) =>
      nodes.map(({ target }) => {
        const at = String(target[0]);
        return `${id}: ${document.querySelector(at)?.closest(".gu-legend") ? ".gu-legend" : at}`;
      }),
    );
    return [...new Set(found)].sort();
  });
}

const EVERY_FLOAT = "legend=1&tools=1&meter=1&interact=1&note=Click%20a%20node.";

/** A state to scan: its page, what shows once it is there, the gaps known in it, and how to open it. */
const STATES: { name: string; url: string; open: string; known?: string[]; act?: (page: Page) => Promise<void> }[] = [
  ...PRESETS.map((preset) => ({
    name: `the 2.5D stage with every float, ${preset}`,
    url: `/?dimension=2.5d&preset=${preset}&${EVERY_FLOAT}`,
    open: ".gu-graph[data-layout=done] .gu-dimension-switch",
    known: LEGEND,
  })),
  {
    name: "print in 2D, its categories in four shapes and the legend's swatches in them",
    url: "/?preset=print&legend=1",
    open: '.gu-graph[data-layout=done] .gu-swatch[data-shape="triangle"]',
    known: LEGEND,
  },
  {
    name: "a graph the density pass shrinks to the floor, its nodes 3 px",
    url: "/?nodes=1500&edges=4500&gen=communities&layout=classic&legend=1",
    open: ".gu-graph[data-layout=done]",
    known: LEGEND,
  },
  {
    name: "a hidden category and a lower layer beside a search",
    url: "/?legend=1&hide=Person&layers=Lab&highlight=graph",
    open: ".gu-graph[data-layout=done]:has(li[data-hidden=true]) .gu-legend-lowered",
    known: LEGEND,
  },
  {
    name: "lasso select pressed",
    url: "/?interact=1&legend=1",
    open: ".gu-lasso-toggle[data-pressed]",
    known: LEGEND,
    act: (page) => page.getByRole("button", { name: "Lasso select" }).click(),
  },
  { name: "3D", url: "/?part=graph3d&toggles=1&meter=1&tools=1", open: ".gu-graph3d[data-layout=done]" },
  {
    name: "3D with a lit path, its badges, note and Find in the database",
    url: "/?part=path&dimension=3d",
    open: '.gu-graph3d[data-layout=done] .gu-graph-badge[data-node="p17"]:not([hidden])',
  },
  {
    name: "3D with a name on the keyboard cursor",
    url: "/?part=graph3d",
    open: ".gu-graph3d-cursor",
    act: async (page) => {
      await expect(page.locator(".gu-graph3d[data-layout=done]")).toBeVisible();
      await page.locator(".gu-graph3d-stage").focus();
      await page.keyboard.press("ArrowRight");
    },
  },
  { name: "a path and its badges", url: "/?part=path", open: ".gu-graph[data-layout=done] .gu-graph-path-ask", known: LEGEND },
  { name: "the timeline", url: "/?part=timeline", open: ".gu-timeline", known: LEGEND },
  { name: "a relationship's card", url: "/?part=details", open: ".gu-relationship-card" },
  { name: "a node's card", url: "/?part=details&node=1", open: ".gu-node-details-card" },
  { name: "a node's card as a sheet", url: "/?part=details&node=1&sheet=1", open: ".gu-card-sheet" },
  {
    name: "an open menu",
    url: "/?tools=1",
    open: ".gu-menu",
    known: LEGEND,
    act: (page) => page.getByRole("button", { name: "Layout", exact: true }).click(),
  },
  {
    name: "PresetPicker, its list open",
    url: "/?part=presets",
    open: '[role="listbox"] [role="option"]',
    known: LEGEND,
    act: (page) => page.getByRole("combobox", { name: "Colours" }).click(),
  },
  {
    name: "Select without a label of its own in a UI SDK Field, its list open with each option's detail",
    url: "/?part=select",
    open: '[role="listbox"] .gu-select-item-detail',
    act: (page) => page.getByRole("combobox", { name: "Role" }).click(),
  },
  { name: "a disabled Select, and one named by aria-label", url: "/?part=select", open: ".gu-select-trigger[data-disabled]" },
  {
    name: "a label's style popover",
    url: "/?legend=1",
    open: ".gu-style-popover",
    known: LEGEND,
    act: (page) => page.getByRole("button", { name: "Change style of Person" }).click(),
  },
];

for (const { name, url, open, known = [], act } of STATES) {
  test(`axe finds nothing new: ${name}`, async ({ page }) => {
    // Faded in or out half way, a text has less contrast than it ends with
    await page.emulateMedia({ reducedMotion: "reduce" });
    for (const theme of ["dark", "light"]) {
      await page.goto(`${url}&theme=${theme}`);
      await act?.(page);
      await expect(page.locator(open).first()).toBeVisible();
      await page.evaluate(() => Promise.all(document.getAnimations().map((a) => a.finished.catch(() => undefined))));
      // A gap that is fixed fails here too: take it off the list
      expect(await scan(page), theme).toEqual(known);
    }
  });
}
