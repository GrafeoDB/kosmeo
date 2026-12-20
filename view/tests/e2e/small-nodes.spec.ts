/* eslint-disable @typescript-eslint/no-explicit-any -- the demo's window.__gu hooks */
import { expect, test, type Page } from "@playwright/test";

// A graph the density pass shrinks to its floor: nodes drawn at RADIUS_MIN_PX (3 px), each a 2 px ring in its
// category's colour over a 1 px fill (a triangle or diamond as large as that circle). Each preset and theme: a node drawn
// at the floor shows its legend colour. The axe scan of this graph is a11y.spec.ts's
const PRESETS = ["kosmeo", "neutral", "high-contrast", "colour-blind", "print"] as const;
const THEMES = ["dark", "light"] as const;
/** density.ts's RADIUS_MIN_PX. */
const FLOOR_PX = 3;
/** How far a sampled pixel may sit from the legend colour, per channel (0 to 255): the ring's own antialiasing. */
const TOLERANCE = 24;
/** How many of the 29 pixels within FLOOR_PX of the node's centre must be in its legend colour: a quarter of them. */
const LEGEND_PIXELS = 8;
const FLOOR_GRAPH = "part=graph&nodes=1500&edges=4500&gen=communities&layout=classic&legend=1";
const DRAWN_WAIT = 60_000;
test.describe.configure({ timeout: DRAWN_WAIT + 30_000 });

async function drawn(page: Page, url: string): Promise<void> {
  await page.goto(url);
  await expect(page.locator(".gu-graph")).toHaveAttribute("data-layout", "done", { timeout: DRAWN_WAIT });
  await page.evaluate(() => (window as any).__gu.settled());
  // The density measures once the drawing has been still for a moment
  await expect.poll(() => page.evaluate(() => (window as any).__gu.drawing().nodeScale)).toBeLessThan(1);
  await page.mouse.move(0, 0);
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
}

/** The node drawn at the floor that sits farthest from any other on screen, inside the stage and clear of its floats. */
function loneFloorNode(page: Page) {
  return page.evaluate(() => {
    const gu = (window as any).__gu;
    const scale = gu.drawing().nodeScale;
    const stage = document.querySelector(".gu-graph")!.getBoundingClientRect();
    const floats = [...document.querySelectorAll(".gu-legend, .gu-graph-tools, .gu-graph-note, .gu-float")].map((f) => f.getBoundingClientRect());
    const at: { id: string; x: number; y: number; floor: boolean }[] = [];
    gu.graph.forEachNode((id: string, a: any) => {
      const p = gu.screenOf(id);
      // Drawn at the floor: larger than its size shrunk by the density's factor
      if (p) at.push({ id, ...p, floor: a.inkSize !== undefined && a.inkSize > (a.size ?? 5) * scale });
    });
    let best: { id: string; x: number; y: number; room: number } | null = null;
    for (const p of at) {
      if (!p.floor || p.x < stage.left + 12 || p.x > stage.right - 12 || p.y < stage.top + 12 || p.y > stage.bottom - 12) continue;
      if (floats.some((f) => p.x > f.left - 12 && p.x < f.right + 12 && p.y > f.top - 12 && p.y < f.bottom + 12)) continue;
      let room = Infinity;
      for (const q of at) if (q !== p) room = Math.min(room, Math.hypot(p.x - q.x, p.y - q.y));
      if (!best || room > best.room) best = { id: p.id, x: p.x, y: p.y, room };
    }
    if (!best) return null;
    const category = gu.graph.getNodeAttribute(best.id, "category");
    const row = [...document.querySelectorAll(".gu-legend li")].find((li) => li.querySelector(".gu-legend-name")?.textContent === category);
    const legend = row?.querySelector(".gu-legend-swatch")?.getAttribute("data-colour") ?? null;
    return { ...best, category, legend, shape: gu.graph.getNodeAttribute(best.id, "shape") ?? "circle" };
  });
}

/** The pixels of the page in a 9 by 9 box centred on (x, y), as [r, g, b] rows, read from a screenshot. */
async function pixelsAround(page: Page, x: number, y: number): Promise<number[][][]> {
  const clip = { x: Math.round(x) - 4, y: Math.round(y) - 4, width: 9, height: 9 };
  const png = (await page.screenshot({ clip })).toString("base64");
  return page.evaluate(async (data) => {
    const img = new Image();
    img.src = `data:image/png;base64,${data}`;
    await img.decode();
    const canvas = document.createElement("canvas");
    [canvas.width, canvas.height] = [img.width, img.height];
    const ctx = canvas.getContext("2d")!;
    ctx.drawImage(img, 0, 0);
    const { data: px } = ctx.getImageData(0, 0, img.width, img.height);
    return Array.from({ length: img.height }, (_, r) =>
      Array.from({ length: img.width }, (_, c) => [px[(r * img.width + c) * 4], px[(r * img.width + c) * 4 + 1], px[(r * img.width + c) * 4 + 2]]),
    );
  }, png);
}

const rgb = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
const luminance = ([r, g, b]: number[]) => {
  const c = [r, g, b].map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
  return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
};
const contrast = (a: number[], b: number[]) => {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};

for (const preset of PRESETS) {
  for (const theme of THEMES) {
    test(`a node drawn at the floor shows its legend colour: ${preset} ${theme}`, async ({ page }, info) => {
      test.skip(info.project.name !== "desktop", "the pixels are the same on the phone; one stage samples them");
      await drawn(page, `/?${FLOOR_GRAPH}&preset=${preset}&theme=${theme}`);
      const node = await loneFloorNode(page);
      expect(node, "a node drawn at the floor, clear of the others").not.toBeNull();
      expect(node!.legend, `the legend's colour for ${node!.category}`).toMatch(/^#[0-9a-f]{6}$/i);
      const legend = rgb(node!.legend!);
      const pixels = await pixelsAround(page, node!.x, node!.y);
      // The pixels whose centre lies within FLOOR_PX of the node's (a pixel's centre is half a pixel into it)
      const [cx, cy] = [node!.x - (Math.round(node!.x) - 4) - 0.5, node!.y - (Math.round(node!.y) - 4) - 0.5];
      const disc = pixels.flatMap((row, r) => row.filter((_, c) => Math.hypot(c - cx, r - cy) <= FLOOR_PX));
      const matching = disc.filter((p) => p.every((v, i) => Math.abs(v - legend[i]) <= TOLERANCE));
      info.annotations.push({ type: "sampled", description: `${node!.shape} in ${node!.legend}: ${matching.length} of ${disc.length} pixels` });
      expect(matching.length, `${node!.shape} pixels within ${TOLERANCE} of ${node!.legend}: ${JSON.stringify(disc)}`).toBeGreaterThanOrEqual(LEGEND_PIXELS);
      // The stage's colour, a corner of the box away from the node; the category colour keeps 3:1 against it (WCAG 1.4.11)
      expect(contrast(legend, pixels[0][0])).toBeGreaterThanOrEqual(3);
    });
  }
}

test("a graph shrunk to the floor is fitted as Fit to view fits it", async ({ page }) => {
  // kosmeo started after the renderer: its first fit comes before the density shrinks the nodes, Fit to view after
  await drawn(page, `/?${FLOOR_GRAPH}&earlystart=0`);
  const camera = () => page.evaluate(() => (window as any).__gu.sigma.getCamera().getState() as { x: number; y: number; ratio: number });
  const first = await camera();
  await page.getByRole("button", { name: "Fit to view" }).click();
  await page.evaluate(() => (window as any).__gu.settled());
  const fitted = await camera();
  for (const key of ["x", "y", "ratio"] as const) expect(fitted[key], key).toBeCloseTo(first[key], 9);
});

for (const theme of THEMES) {
  test(`a graph shrunk to the floor ${theme} screenshot`, async ({ page }, info) => {
    await drawn(page, `/?${FLOOR_GRAPH}&theme=${theme}`);
    await page.evaluate(() => document.fonts.ready);
    await expect(page).toHaveScreenshot(`small-nodes-${theme}-${info.project.name}.png`);
  });
}
