import { expect, test, type Page } from "@playwright/test";
import { LAYOUT_CAP_MS } from "../../src/graph/layout.js";

// A layout ends by the time limit at the latest, and a slow machine may use all of it
const LAYOUT_WAIT = LAYOUT_CAP_MS + 10_000;
// A test waits for two layouts at most, with room for its steps around them
test.describe.configure({ timeout: 2 * LAYOUT_WAIT + 10_000 });

// A page under the given worker-src. Chromium does not throw for a refused worker: it fails later with an error event.
// The package's workers are files of its own ('self')
async function withWorkerSrc(page: Page, policy: string) {
  await page.route(
    (url) => url.pathname === "/",
    async (route) => {
      const response = await route.fetch();
      const html = (await response.text()).replace("<head>", `<head><meta http-equiv="Content-Security-Policy" content="worker-src ${policy}">`);
      await route.fulfill({ response, body: html });
    },
  );
  const refused: string[] = [];
  page.on("console", (message) => {
    if (/Content Security Policy|worker-src/i.test(message.text())) refused.push(message.text());
  });
  return refused;
}

test("under worker-src 'self' alone, kosmeo lays the graph out in its worker, on WebAssembly", async ({ page }) => {
  const refused = await withWorkerSrc(page, "'self'");
  await page.goto("/?part=graph&theme=dark&layout=classic&nodes=300&edges=600");
  await expect(page.locator(".gu-graph")).toHaveAttribute("data-layout", "done", { timeout: LAYOUT_WAIT });
  expect(await page.evaluate(() => window.__gu?.engineTiming?.()?.backend)).toBe("wasm");
  expect(refused).toEqual([]);
});

// A CSP without 'wasm-unsafe-eval' on kosmeo's worker: WebAssembly is refused there, and kosmeo's plain-JS build lays
// the graph out instead. The worker is a file of its own and takes the policy of its own response (not the page's),
// so the policy goes on that response
test("under a CSP without 'wasm-unsafe-eval', kosmeo lays the graph out with its JS build, not the fallback", async ({ page }) => {
  await page.route(
    (url) => /\/engine-(wasm|js)\.worker\.ts$/.test(url.pathname) && url.searchParams.has("worker_file"),
    async (route) => {
      const response = await route.fetch();
      await route.fulfill({ response, headers: { ...response.headers(), "content-security-policy": "script-src 'self'" } });
    },
  );
  // The engine worker's error message, had it given up: the view would then fall back to classic on the main thread
  await page.addInitScript(() => {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const own = window as any;
    own.__fellBack = null;
    const Base = window.Worker;
    window.Worker = class extends Base {
      constructor(...args: ConstructorParameters<typeof Worker>) {
        super(...args);
        this.addEventListener("message", (e: MessageEvent) => {
          if (e.data && typeof e.data === "object" && "error" in e.data) own.__fellBack = String(e.data.error);
        });
      }
    };
  });
  await page.goto("/?part=graph&theme=dark&layout=classic&nodes=300&edges=600");
  // The JS build is about twice as slow as WebAssembly: still well under this
  await expect(page.locator(".gu-graph")).toHaveAttribute("data-layout", "done", { timeout: LAYOUT_WAIT });
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const { fellBack, backend } = await page.evaluate(() => ({ fellBack: (window as any).__fellBack, backend: window.__gu?.engineTiming?.()?.backend }));
  expect(fellBack).toBeNull();
  expect(backend).toBe("js");
});

test("under a CSP that refuses every worker, kosmeo lays the graph out on the main thread, as its worker does", async ({ page, context }) => {
  // No time limit: a limit reached on one page and not the other would move its positions
  test.setTimeout(2 * LAYOUT_WAIT + 10_000);
  const url = "/?part=graph&theme=dark&layout=classic&nodes=300&edges=600&cap=0";
  const placed = () => page.evaluate(() => window.__gu!.graph!.mapNodes((id, a) => `${id} ${a.x} ${a.y}`));
  const refused = await withWorkerSrc(page, "'none'");
  await page.goto(url);
  await expect(page.locator(".gu-graph")).toHaveAttribute("data-layout", "done", { timeout: LAYOUT_WAIT });
  expect(await page.evaluate(() => window.__gu?.engineTiming?.()?.backend)).toBe("wasm, main thread");
  expect(refused.length, "the page did refuse the worker").toBeGreaterThan(0);
  const here = await placed();
  // The same graph in kosmeo's worker: the same positions, to the bit
  const other = await context.newPage();
  await other.goto(url);
  await expect(other.locator(".gu-graph")).toHaveAttribute("data-layout", "done", { timeout: LAYOUT_WAIT });
  expect(await other.evaluate(() => window.__gu?.engineTiming?.()?.backend)).toBe("wasm");
  expect(await other.evaluate(() => window.__gu!.graph!.mapNodes((id, a) => `${id} ${a.x} ${a.y}`))).toEqual(here);
});

test("a layout kosmeo refuses is drawn with classic, and the stage says why", async ({ page }) => {
  // A name kosmeo has no preset for
  await page.goto("/?part=graph&theme=dark&layout=nosuch&nodes=1000&edges=2000");
  await expect(page.locator(".gu-graph")).toHaveAttribute("data-layout", "done", { timeout: LAYOUT_WAIT });
  const note = page.locator('.gu-graph-note[role="status"] > .gu-float');
  await expect(note).toHaveText(/^Shown with classic instead of nosuch: .+\.$/);
  expect(await page.evaluate(() => window.__gu?.engineTiming?.()?.backend)).toBe("wasm");
});

test("under a CSP that refuses every worker, the 3D layout still runs", async ({ page }) => {
  await withWorkerSrc(page, "'none'");
  await page.goto("/?part=graph3d&theme=dark");
  await expect(page.locator(".gu-graph3d")).toHaveAttribute("data-layout", "done", { timeout: LAYOUT_WAIT });
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const positions: [string, number[]][] = await page.evaluate(() => [...(window as any).__gu.three.positions()]);
  expect(positions.length).toBeGreaterThan(0);
  expect(new Set(positions.map(([, p]) => p.join(","))).size).toBe(positions.length);
});
