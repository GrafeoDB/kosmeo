import { chromium, expect, test, type Page } from "@playwright/test";
import { DARK, LIGHT } from "../../src/theme/palette.js";
import { VIEW_NOTES } from "../../src/graph/texts.js";
import { PORT } from "../../playwright.config.js";

const NO_WEBGL_NOTE = VIEW_NOTES.noWebgl;
// GraphView3D's default flyHelpKey: set, the fly help does not open over the canvas
const FLY_HELP_KEY = "kosmeo-view-fly-help";
// A long note, wider than the stage on a phone
const NOTE = "The query matched 20 of 64 nodes and 25 of 152 relationships; the legend counts the whole graph.";

// The demo sets window.__gu = { three, firstPositions, selected, workers, remount } on the 3D page
type Point3 = [number, number, number];
type Cam = { position: Point3; target: Point3; lowered: number };

// The camera's field of view (FOV in scene3d.ts, which this test cannot import: it loads the worker through Vite)
const FOV = 50;

const url = (params = "") => `/?part=graph3d&${params}`;

/** Wait until the density has measured: the 3D view's drawing() the same over two reads half a second apart. */
async function drawingStill(page: Page) {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const read = () => page.evaluate(() => JSON.stringify((window as any).__gu.three.drawing()));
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

/** Wait until the 3D view is up, its layout has stopped and the camera has come to rest. */
async function settled(page: Page) {
  await page.waitForFunction(() => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    return !!(window as any).__gu?.three && document.querySelector(".gu-graph3d")?.getAttribute("data-layout") === "done";
  });
  await page.evaluate(() => document.fonts.ready);
  // The eased fit and the damping end within a few hundred milliseconds: wait until two reads a frame apart agree
  await expect
    .poll(async () => {
      const a = await camera(page);
      await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
      const b = await camera(page);
      return Math.max(...[...a.position, ...a.target].map((v, i) => Math.abs(v - [...b.position, ...b.target][i])));
    })
    .toBeLessThan(1e-9);
}

function positions(page: Page): Promise<[string, Point3][]> {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  return page.evaluate(() => [...(window as any).__gu.three.positions()]);
}

function camera(page: Page): Promise<Cam> {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  return page.evaluate(() => (window as any).__gu.three.camera());
}

const distance = (c: Cam) => Math.hypot(...c.position.map((v, i) => v - c.target[i]));

/** Each node's centre on screen (page pixels) and its distance from the camera, from the camera's state. */
function projected(page: Page) {
  return page.evaluate((fov) => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const { three } = (window as any).__gu;
    const { position: eye, target, lowered } = three.camera() as Cam;
    const sub = (a: number[], b: number[]) => a.map((v, i) => v - b[i]);
    const dot = (a: number[], b: number[]) => a.reduce((s, v, i) => s + v * b[i], 0);
    const cross = (a: number[], b: number[]) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    const unit = (a: number[]) => a.map((v) => v / Math.hypot(...a));
    const forward = unit(sub(target, eye));
    const right = unit(cross(forward, [0, 1, 0]));
    const up = cross(right, forward);
    const box = document.querySelector(".gu-graph3d-canvas")!.getBoundingClientRect();
    const tan = Math.tan((fov * Math.PI) / 360);
    return ([...three.positions()] as [string, Point3][]).map(([id, p]) => {
      const d = sub(p, eye);
      const z = dot(d, forward);
      const x = dot(d, right) / (z * tan * (box.width / box.height));
      const y = dot(d, up) / (z * tan);
      return { id, z, x: box.left + ((x + 1) / 2) * box.width, y: box.top + ((1 - y) / 2 + lowered) * box.height };
    });
  }, FOV);
}

/** Where each drawn caption is on screen (page pixels): what the canvas shows, placed from the camera each frame. */
function captions(page: Page): Promise<Record<string, [number, number]>> {
  return page.evaluate(() =>
    Object.fromEntries(
      [...document.querySelectorAll<HTMLElement>(".gu-graph3d-labels span")]
        .filter((s) => s.style.visibility !== "hidden")
        .map((s) => [s.textContent, [s.getBoundingClientRect().left, s.getBoundingClientRect().top]]),
    ),
  );
}

/** How much larger the graph is drawn now than in `before`: the median growth of the distances between captions drawn both times. */
async function growth(page: Page, before: Record<string, [number, number]>): Promise<number> {
  const after = await captions(page);
  const both = Object.keys(before).filter((k) => k in after);
  const ratios: number[] = [];
  for (const a of both) {
    for (const b of both) {
      const was = Math.hypot(before[a][0] - before[b][0], before[a][1] - before[b][1]);
      if (a < b && was > 20) ratios.push(Math.hypot(after[a][0] - after[b][0], after[a][1] - after[b][1]) / was);
    }
  }
  ratios.sort((x, y) => x - y);
  return ratios[Math.floor(ratios.length / 2)] ?? 0;
}

/** The share of the stage's pixels that differ from the background colour. */
async function drawnShare(page: Page, background: string): Promise<number> {
  const png = (await page.locator(".gu-graph3d-stage").screenshot()).toString("base64");
  return page.evaluate(
    async ({ png, background }) => {
      const image = new Image();
      image.src = `data:image/png;base64,${png}`;
      await image.decode();
      const canvas = Object.assign(document.createElement("canvas"), { width: image.width, height: image.height });
      const ctx = canvas.getContext("2d")!;
      ctx.drawImage(image, 0, 0);
      const { data } = ctx.getImageData(0, 0, image.width, image.height);
      const bg = [1, 3, 5].map((i) => parseInt(background.slice(i, i + 2), 16));
      let differ = 0;
      for (let i = 0; i < data.length; i += 4) {
        if (Math.abs(data[i] - bg[0]) + Math.abs(data[i + 1] - bg[1]) + Math.abs(data[i + 2] - bg[2]) > 12) differ++;
      }
      return differ / (data.length / 4);
    },
    { png, background },
  );
}

for (const theme of ["dark", "light"] as const) {
  test.describe(`3D view, ${theme}`, () => {
    test("draws the graph over the theme's background", async ({ page }) => {
      await page.goto(url(`theme=${theme}`));
      await settled(page);
      await expect(page.getByRole("region", { name: "3D graph" })).toBeVisible();
      await expect(page.locator("canvas")).toHaveCount(1);
      const share = await drawnShare(page, theme === "dark" ? DARK.background : LIGHT.background);
      expect(share).toBeGreaterThan(0.01);
      // The corner, away from the framed cloud, is the background itself
      expect(share).toBeLessThan(0.9);
    });

    test("a click on a node selects it, and a click on the empty space clears it", async ({ page }) => {
      await page.goto(url(`theme=${theme}`));
      await settled(page);
      // The node nearest the camera: nothing covers its centre
      const nodes = await projected(page);
      const front = nodes.reduce((a, b) => (b.z < a.z ? b : a));
      await page.mouse.click(front.x, front.y);
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      await expect.poll(() => page.evaluate(() => (window as any).__gu.selected)).toBe(front.id);
      // A spot well away from every node
      const box = (await page.locator(".gu-graph3d-canvas").boundingBox())!;
      const spots = [
        [0.08, 0.5],
        [0.92, 0.5],
        [0.5, 0.08],
        [0.5, 0.92],
        [0.08, 0.92],
      ].map(([fx, fy]) => ({ x: box.x + fx * box.width, y: box.y + fy * box.height }));
      const empty = spots.find((s) => nodes.every((n) => Math.hypot(n.x - s.x, n.y - s.y) > 60))!;
      await page.mouse.click(empty.x, empty.y);
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      await expect.poll(() => page.evaluate(() => (window as any).__gu.selected)).toBeNull();
    });

    test("switching the theme repaints in place: the positions and the camera stay", async ({ page }) => {
      await page.goto(url(`theme=${theme}`));
      await settled(page);
      const before = { positions: await positions(page), camera: await camera(page) };
      const other = theme === "dark" ? "light" : "dark";
      await page.getByRole("button", { name: `Switch to ${other} theme` }).click();
      await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
      expect(await positions(page)).toEqual(before.positions);
      const after = await camera(page);
      [...after.position, ...after.target].forEach((v, i) => expect(v).toBeCloseTo([...before.camera.position, ...before.camera.target][i], 9));
      // The background is the other theme's now
      const share = await drawnShare(page, other === "dark" ? DARK.background : LIGHT.background);
      expect(share).toBeGreaterThan(0.01);
      expect(share).toBeLessThan(0.9);
    });

    test(`screenshot ${theme}`, async ({ page }, info) => {
      // Reduced motion: no eased camera, so the frame is the same on every run
      await page.emulateMedia({ reducedMotion: "reduce" });
      await page.goto(url(`theme=${theme}`));
      await settled(page);
      await drawingStill(page);
      await expect(page).toHaveScreenshot(`graph3d-${theme}-${info.project.name}.png`);
    });
  });
}

// A lit result in 3D: the switch, the tools and the note along the top, Fly and Fit and the meter at the foot. A node's
// centre with a few pixels round it (its drawn radius is not handed out) stays clear of them, after the first fit and
// after Fit
for (const size of ["", "short", "square"] as const) {
  // Short: the floats take more than a third of the stage's height. Square: no tools or note, so the cloud would reach
  // the meter and the buttons
  const short = size === "short";
  test(`the fit, the first one and Fit, keeps every node clear of the floats at the top and the foot${size && `, on a ${size} stage`}`, async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "reduce" });
    if (short) await page.setViewportSize({ width: page.viewportSize()!.width, height: 300 });
    if (size === "square") await page.setViewportSize({ width: 300, height: 398 });
    // 1,000 nodes: a cloud that fills the fitted sphere up to the top band
    // Many small components (300 nodes, 200 relationships) lie around the outside of the sphere
    const graph = size === "square" ? "nodes=300&edges=200" : `nodes=1000&edges=2000&tools=1&note=${encodeURIComponent(NOTE)}`;
    await page.goto(url(`theme=dark&meter=1&${graph}`));
    await settled(page);
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const lowered = await page.evaluate(() => ((window as any).__gu.three.camera() as Cam).lowered);
    if (short) expect(lowered, "a band over a third of the stage").toBeGreaterThan(1 / 6);
    const covered = async () => {
      const floats = await page.evaluate(() =>
        [...document.querySelectorAll<HTMLElement>(".gu-view-switch, .gu-graph-tools, .gu-graph-note > .gu-float, .gu-graph3d-controls, .gu-graph-meter")]
          .map((el) => el.getBoundingClientRect().toJSON() as DOMRect)
          .filter((b) => b.width > 0),
      );
      const r = 4;
      return (await projected(page))
        .filter((n) => floats.some((f) => n.x - r < f.right && f.left < n.x + r && n.y - r < f.bottom && f.top < n.y + r))
        .map((n) => n.id);
    };
    expect(await covered(), "first fit").toEqual([]);
    await page.locator(".gu-graph3d-stage").focus();
    await page.keyboard.press("+");
    await page.keyboard.press("+");
    await page.getByRole("button", { name: "Fit", exact: true }).click();
    await expect.poll(covered, { message: "Fit" }).toEqual([]);
  });
}

test("under reduced motion the nodes show at their final layout from the first frame", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(url("theme=dark"));
  await settled(page);
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const first = await page.evaluate(() => (window as any).__gu.firstPositions);
  expect(first).toEqual(await positions(page));
});

test("in motion the layout settles in view: the first positions are not the last", async ({ page }) => {
  await page.goto(url("theme=dark"));
  await settled(page);
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const first = await page.evaluate(() => (window as any).__gu.firstPositions);
  expect(first).not.toEqual(await positions(page));
});

test("a tap while the layout runs is no camera move: the final layout is still framed", async ({ page }) => {
  // Enough nodes that the layout can still be running when the tap lands
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
  await page.goto(url("theme=dark&nodes=600&edges=900"));
  // A real move first: the mouse pointer (id 1) is then active, so the controls can capture it as for a real press
  const box = (await page.getByRole("region", { name: "3D graph" }).boundingBox())!;
  await page.mouse.move(box.x + 8, box.y + 8);
  // The tap is delivered in the task that sees the layout running: the worker's last message and the render that
  // follows it cannot run in between, so no machine speed moves the tap after the layout's end. The events are the
  // ones the canvas's tap listeners take (pointerdown, then pointerup on the same spot), as a mouse click sends them.
  await page.waitForFunction(
    () => {
      const canvas = document.querySelector<HTMLCanvasElement>(".gu-graph3d canvas");
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      if (!(window as any).__gu?.three || !canvas || document.querySelector(".gu-graph3d")?.getAttribute("data-layout") !== "running") return false;
      const box = canvas.getBoundingClientRect();
      const init = { clientX: box.left + 8, clientY: box.top + 8, pointerType: "mouse", pointerId: 1, isPrimary: true, button: 0, bubbles: true };
      canvas.dispatchEvent(new PointerEvent("pointerdown", { ...init, buttons: 1 }));
      canvas.dispatchEvent(new PointerEvent("pointerup", init));
      // The layout is still running after the tap, or this test proves nothing
      return document.querySelector(".gu-graph3d")?.getAttribute("data-layout") === "running";
    },
    null,
    { polling: "raf" },
  );
  // A tap that reached the orbit controls throws nothing (a synthetic id they cannot capture would)
  expect(errors).toEqual([]);
  await settled(page);
  const after = await camera(page);
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  await page.evaluate(() => (window as any).__gu.three.fit());
  await settled(page);
  const fitted = await camera(page);
  [...after.position, ...after.target].forEach((v, i) => expect(v).toBeCloseTo([...fitted.position, ...fitted.target][i], 3));
});

test("a tap during the final fit's ease leaves the ease running: the camera still ends framed", async ({ page }) => {
  await page.goto(url("theme=dark&nodes=600&edges=900"));
  const box = (await page.getByRole("region", { name: "3D graph" }).boundingBox())!;
  await page.mouse.move(box.x + 8, box.y + 8);
  // The ease onto the final layout starts as the layout is done and lasts 200 ms: the tap lands inside it
  await page.waitForFunction(() => document.querySelector(".gu-graph3d")?.getAttribute("data-layout") === "done", null, { polling: "raf" });
  await page.mouse.down();
  await page.mouse.up();
  await settled(page);
  const after = await camera(page);
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  await page.evaluate(() => (window as any).__gu.three.fit());
  await settled(page);
  const fitted = await camera(page);
  [...after.position, ...after.target].forEach((v, i) => expect(v).toBeCloseTo([...fitted.position, ...fitted.target][i], 3));
});

test("given positions are used as given, without a layout worker", async ({ page }) => {
  await page.goto(url("theme=dark&given=1"));
  await settled(page);
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const { firstPositions, workers } = await page.evaluate(() => (window as any).__gu);
  expect(await positions(page)).toEqual(firstPositions);
  expect(firstPositions.every(([, p]: [string, Point3]) => p.every(Number.isFinite))).toBe(true);
  expect(workers.created).toBe(0);
});

test("a StrictMode mount, an unmount and a remount leave one canvas and one worker each", async ({ page }) => {
  await page.goto(url("theme=dark"));
  await settled(page);
  await expect(page.locator("canvas")).toHaveCount(1);
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const workers = () => page.evaluate(() => ({ ...(window as any).__gu.workers }));
  expect(await workers()).toEqual({ created: 1, live: 0 });
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  await page.evaluate(() => (window as any).__gu.remount());
  await settled(page);
  await expect(page.locator("canvas")).toHaveCount(1);
  expect(await workers()).toEqual({ created: 2, live: 0 });
  // Away to the table and back: the 3D canvas goes with the view
  await page.getByRole("radio", { name: "Table" }).click();
  await expect(page.locator("canvas")).toHaveCount(0);
  await page.getByRole("radio", { name: "3D" }).click();
  await settled(page);
  await expect(page.locator("canvas")).toHaveCount(1);
});

test("the keyboard turns the view with Shift, zooms and fits; Tab reaches the canvas, then the Fly and Fit buttons", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(url("theme=dark"));
  await settled(page);
  const region = page.getByRole("region", { name: "3D graph" });
  await page.getByRole("button", { name: "Switch to light theme" }).focus();
  await page.keyboard.press("Tab");
  await expect(region).toBeFocused();
  // A visible focus ring from the tokens
  expect(await region.evaluate((el) => getComputedStyle(el).outlineStyle)).toBe("solid");
  const fitted = await camera(page);

  await page.keyboard.press("Shift+ArrowRight");
  const orbited = await camera(page);
  expect(orbited.position).not.toEqual(fitted.position);
  expect(distance(orbited)).toBeCloseTo(distance(fitted), 6);
  await page.keyboard.press("Shift+ArrowUp");
  expect((await camera(page)).position[1]).toBeGreaterThan(orbited.position[1]);

  await page.keyboard.press("+");
  expect(distance(await camera(page))).toBeLessThan(distance(fitted) * 0.9);
  await page.keyboard.press("-");
  await page.keyboard.press("-");
  expect(distance(await camera(page))).toBeGreaterThan(distance(fitted) * 1.1);
  await page.keyboard.press("0");
  expect(distance(await camera(page))).toBeCloseTo(distance(fitted), 6);

  // The Fit button, after Fly, frames the graph again after a zoom
  await page.keyboard.press("+");
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Fly" })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Fit" })).toBeFocused();
  await page.keyboard.press("Enter");
  expect(distance(await camera(page))).toBeCloseTo(distance(fitted), 6);
});

/** What the view's asked-for names say, and the keyboard cursor's ring, in page pixels. */
function named(page: Page) {
  return page.evaluate(() => {
    const layer = document.querySelector(".gu-graph3d-names")!;
    const ring = layer.querySelector<HTMLElement>(".gu-graph3d-cursor")!;
    return {
      names: [...layer.querySelectorAll("span")].filter((s) => s.style.visibility !== "hidden").map((s) => s.textContent),
      ring: ring.hidden ? null : (ring.getBoundingClientRect().toJSON() as DOMRect),
    };
  });
}

// Short and narrow, so the cursor's node is often off the stage or under a float until the view pans to it
test("the keyboard steps through the nodes: each ringed, named and said, on the stage and clear of the floats; Enter selects", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.setViewportSize({ width: 390, height: 420 });
  await page.goto(url("theme=dark&tools=1&meter=1"));
  await settled(page);
  await page.locator(".gu-graph3d-stage").focus();
  for (let i = 0; i < 4; i++) await page.keyboard.press("+");
  const status = page.getByRole("status", { name: "Graph cursor" });
  const stage = (await page.locator(".gu-graph3d-stage").boundingBox())!;
  const said = new Set<string>();
  for (const key of ["Home", "ArrowRight", "ArrowDown", "ArrowDown", "ArrowLeft", "ArrowUp", "ArrowUp", "ArrowRight", "End", "Home"]) {
    await page.keyboard.press(key);
    const text = (await status.textContent())!;
    said.add(text);
    await expect.poll(async () => (await named(page)).names).toEqual([text.split(", ")[0]]);
    const { ring } = await named(page);
    expect(ring, key).not.toBeNull();
    expect(ring!.left, key).toBeGreaterThanOrEqual(stage.x);
    expect(ring!.right, key).toBeLessThanOrEqual(stage.x + stage.width);
    expect(ring!.top, key).toBeGreaterThanOrEqual(stage.y);
    expect(ring!.bottom, key).toBeLessThanOrEqual(stage.y + stage.height);
    const under = await page.evaluate(
      (r) =>
        [...document.querySelectorAll<HTMLElement>(".gu-view-switch, .gu-graph-tools, .gu-graph3d-controls, .gu-graph-meter")]
          .filter((el) => {
            const b = el.getBoundingClientRect();
            return r.left < b.right && b.left < r.right && r.top < b.bottom && b.top < r.bottom;
          })
          .map((el) => el.className),
      ring!,
    );
    expect(under, key).toEqual([]);
  }
  expect(said.size).toBeGreaterThan(4);
  await page.keyboard.press("Enter");
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  expect(await page.evaluate(() => (window as any).__gu.selected)).not.toBeNull();
  // Tab leaves the stage, and the ring with it
  await page.keyboard.press("Tab");
  await expect(status).toHaveText("");
  await expect.poll(async () => (await named(page)).ring).toBeNull();
});

test("a press and drag on the stage takes focus out of a text field, without the ring or the cursor, so a key types nothing there", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(url("theme=dark"));
  await settled(page);
  const region = page.getByRole("region", { name: "3D graph" });
  // A keyboard cursor from before, which a pointer's focus doesn't show
  await region.focus();
  await page.keyboard.press("Home");
  await expect.poll(async () => (await named(page)).ring).not.toBeNull();
  // A query field in the page's header, beside the graph, as an app's editor
  await page.evaluate(() => {
    const field = Object.assign(document.createElement("textarea"), { rows: 1 });
    field.setAttribute("aria-label", "Query");
    field.style.height = "24px";
    document.querySelector(".demo-top")!.append(field);
  });
  const query = page.getByRole("textbox", { name: "Query" });
  await query.focus();
  await query.pressSequentially("MATCH (n)");
  await expect.poll(async () => (await named(page)).ring).toBeNull();
  const box = (await region.boundingBox())!;
  const before = await camera(page);
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2 + 60, box.y + box.height / 2 + 20, { steps: 6 });
  await page.mouse.up();
  await expect(region).toBeFocused();
  // The drag still turns the view
  expect((await camera(page)).position).not.toEqual(before.position);
  await page.keyboard.press("s");
  await expect(query).toHaveValue("MATCH (n)");
  expect(await region.evaluate((el) => getComputedStyle(el).outlineStyle)).toBe("none");
  expect((await named(page)).ring).toBeNull();
  // A key the stage takes brings both back
  await page.keyboard.press("ArrowRight");
  await expect.poll(async () => (await named(page)).ring).not.toBeNull();
  expect(await region.evaluate((el) => getComputedStyle(el).outlineStyle)).toBe("solid");
});

test("a name starts past the keyboard cursor's ring, and past the selected node's halo", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(url("theme=dark"));
  await settled(page);
  await page.locator(".gu-graph3d-stage").focus();
  /** How far the name is from the node's centre, less the radius drawn round it: the ring's, or the halo's at 1.45 of the node's. */
  const gap = (halo: boolean) =>
    page.evaluate((halo) => {
      const layer = document.querySelector(".gu-graph3d-names")!;
      const ring = layer.querySelector(".gu-graph3d-cursor")!.getBoundingClientRect();
      const name = [...layer.querySelectorAll("span")].find((s) => s.style.visibility !== "hidden" && s.textContent)?.getBoundingClientRect();
      // Drawn in the scene's next frame
      if (!name) return -Infinity;
      const [x, y] = [ring.x + ring.width / 2, ring.y + ring.height / 2];
      const away = Math.max(name.left - x, x - name.right, name.top - y, y - name.bottom);
      return away - (halo ? (ring.width / 2 - 5) * 1.45 : ring.width / 2);
    }, halo);
  await page.keyboard.press("Home");
  await expect.poll(() => gap(false)).toBeGreaterThan(0);
  await page.keyboard.press("Enter");
  await expect.poll(() => gap(true)).toBeGreaterThan(0);
});

test("the node under the mouse says its name above 300 nodes too, and Escape hides it", async ({ page }, info) => {
  test.skip(info.project.name === "phone", "a finger has no hover");
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(url("theme=dark&nodes=400&edges=600"));
  await settled(page);
  const nearest = (await projected(page)).sort((a, b) => a.z - b.z)[0];
  await page.mouse.move(nearest.x, nearest.y);
  await expect.poll(async () => (await named(page)).names).toHaveLength(1);
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await named(page)).names).toEqual([]);
});

test("without WebGL the view says so", async () => {
  // Its own browser: WebGL is a launch switch, not a context option
  const browser = await chromium.launch({ args: ["--disable-webgl", "--disable-webgl2"] });
  try {
    const page = await browser.newPage({ colorScheme: "dark" });
    await page.goto(`http://localhost:${PORT}${url("theme=dark")}`);
    await expect(page.getByText(NO_WEBGL_NOTE)).toBeVisible();
    await expect(page.locator("canvas")).toHaveCount(0);
    await expect(page.getByRole("region", { name: "3D graph" })).toHaveCount(0);
  } finally {
    await browser.close();
  }
});

test("fly mode: switched on by a click, Up held moves the camera and its target forward along the view", async ({ page }) => {
  // Reduced motion: the final layout from the first frame, and no eased fit to wait out
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(url("theme=dark"));
  await settled(page);
  await page.evaluate((key) => localStorage.setItem(key, "1"), FLY_HELP_KEY);
  await page.getByRole("button", { name: "Fly" }).click();
  await expect(page.getByRole("button", { name: "Fly" })).toHaveAttribute("aria-pressed", "true");
  // Switching on hands the keys to the canvas, with its focus ring
  const region = page.getByRole("region", { name: "3D graph" });
  await expect(region).toBeFocused();
  expect(await region.evaluate((el) => getComputedStyle(el).outlineStyle)).toBe("solid");
  const before = await camera(page);
  const drawn = await captions(page);
  const view = before.target.map((v, i) => v - before.position[i]);
  await page.keyboard.down("ArrowUp");
  // Held until the camera has gone a tenth of the way to its target
  await expect.poll(async () => Math.hypot(...(await camera(page)).position.map((v, i) => v - before.position[i]))).toBeGreaterThan(distance(before) / 10);
  await page.keyboard.up("ArrowUp");
  const after = await camera(page);
  const step = after.position.map((v, i) => v - before.position[i]);
  const moved = Math.hypot(...step);
  // Straight ahead, and the target carried along: the view direction is unchanged
  expect(step.reduce((s, v, i) => s + v * view[i], 0) / (moved * Math.hypot(...view))).toBeCloseTo(1, 6);
  after.target.forEach((v, i) => expect(v - before.target[i]).toBeCloseTo(step[i], 6));
  // On screen: the graph drawn larger, as the camera came closer
  await expect.poll(() => growth(page, drawn)).toBeGreaterThan(1.05);
});

test("fly mode follows the wall clock: at 2 frames a second, Up held 1.2 s still brings the graph much closer on screen", async ({ page }) => {
  // A background window's frame rate: each frame half a second after the last
  await page.addInitScript(() => {
    const raf = window.requestAnimationFrame.bind(window);
    window.requestAnimationFrame = (cb) => window.setTimeout(() => raf(cb), 500);
  });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(url("theme=dark"));
  await settled(page);
  await page.evaluate((key) => localStorage.setItem(key, "1"), FLY_HELP_KEY);
  await page.getByRole("button", { name: "Fly" }).click();
  const drawn = await captions(page);
  await page.keyboard.down("ArrowUp");
  // The hold is the input here, not a wait for a state
  await page.waitForTimeout(1200);
  await page.keyboard.up("ArrowUp");
  // About 1.5 times as large on a desktop and 1.2 on a phone (further back to fit its width) at any frame rate; a
  // speed tied to the frames reached about 1.05 here
  await expect.poll(() => growth(page, drawn)).toBeGreaterThan(1.1);
});

test("fly mode switched on from the keyboard takes the canvas too, and switched off leaves focus where it is", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(url("theme=dark"));
  await settled(page);
  await page.evaluate((key) => localStorage.setItem(key, "1"), FLY_HELP_KEY);
  const fly = page.getByRole("button", { name: "Fly" });
  await fly.focus();
  await page.keyboard.press("Enter");
  const region = page.getByRole("region", { name: "3D graph" });
  await expect(region).toBeFocused();
  const before = await camera(page);
  await page.keyboard.down("ArrowUp");
  await expect.poll(async () => Math.hypot(...(await camera(page)).position.map((v, i) => v - before.position[i]))).toBeGreaterThan(0);
  await page.keyboard.up("ArrowUp");
  await fly.focus();
  await page.keyboard.press("Enter");
  await expect(fly).toHaveAttribute("aria-pressed", "false");
  await expect(fly).toBeFocused();
});

test("a 3D view whose container has no height says so, once, and floats nothing over the page", async ({ page }) => {
  const warnings: string[] = [];
  page.on("console", (m) => {
    if (m.type() === "warning" && m.text().includes("no height")) warnings.push(m.text());
  });
  await page.goto("/?part=graph3d&flat=1");
  await expect(page.locator(".gu-graph3d > .gu-state-note")).toHaveText(VIEW_NOTES.noSize);
  await expect(page.locator(".gu-graph3d")).toHaveAttribute("data-flat", "true");
  // Everything but the note is hidden: the floats (Fly, Fit, the tools, the captions) and the stage, out of the tab order
  const rest = page.locator(".gu-graph3d > :not(.gu-state-note)");
  expect(await rest.count()).toBeGreaterThan(1);
  for (const part of await rest.all()) await expect(part).toBeHidden();
  await expect(page.getByRole("button", { name: "Fit" })).toBeHidden();
  expect(warnings).toHaveLength(1);
});
