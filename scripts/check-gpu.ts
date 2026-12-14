// Checks that levels of `classic` and `multilevel` and the descent of `stress` give the same bytes on the GPU as on the CPU: lays out a few graphs both ways in a
// browser, every level from 200 nodes on the GPU; then ("device") what `runLayout`'s device option promises. Prints the
// adapter; without one it fails, unless --allow-none.
// Run after build-wasm: node scripts/check-gpu.ts [--firefox] [--low-power] [--software] [--allow-none]
// [--browser=PATH] [--pkg=DIR] [NAME ...]
import { createServer } from "node:http";
import { readFileSync } from "node:fs";
import { extname, join, normalize } from "node:path";
import { chromium, firefox } from "playwright";

const args = process.argv.slice(2);
const has = (flag: string): boolean => args.includes(flag);
const value = (flag: string): string | undefined => args.find((a) => a.startsWith(`${flag}=`))?.slice(flag.length + 1);
const names = args.filter((a) => !a.startsWith("--"));
const ROOT = join(import.meta.dirname, "..");
const TYPES: Record<string, string> = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm" };
const ROOTS: Record<string, string> = { pkg: value("--pkg") ?? join(ROOT, "crates/bindings/wasm/pkg"), page: join(ROOT, "scripts/gpu") };

// `weights`: from the first to the second, each power of ten as often as the next. `back`: hand each level back after so
// many iterations. `start`: so many nodes of every ten start on one spot, the others apart, over `flat` axes or all
type Graph = { flat?: number; name: string; nodes: number; count: number; clustered?: boolean; star?: boolean; from?: number; back?: number; start?: number; weights?: [number, number]; options?: object };
const GRAPHS: Graph[] = [
  { name: "uniform-1000", nodes: 1_000, count: 4_000 },
  { name: "uniform-1000, levels handed back half-way", nodes: 1_000, count: 4_000, back: 8 },
  { name: "clustered-9001", nodes: 9_001, count: 36_004, clustered: true },
  { name: "uniform-20000", nodes: 20_000, count: 80_000 },
  ...Object.entries({
    "constant gravity": { options: { gravityGrows: false } },
    "strong gravity": { options: { gravity: 1e5 } },
    "theta 0": { options: { theta: 0 } },
    "theta 2": { options: { theta: 2 } },
    "hubs outside": { options: { hubs: "outside" } },
    "hubs in the centre": { options: { hubs: "centre" } },
    "smooth motion": { options: { motion: "smooth" } },
    "smooth motion, handed back": { options: { motion: "smooth" }, back: 8 },
    "cluster separation 0.5": { options: { clusterSeparation: 0.5 } },
    "cluster separation 1": { options: { clusterSeparation: 1 } },
    "weights 1 to 100": { weights: [1, 100] },
    "weights 0.001 to 1e6": { weights: [1e-3, 1e6] },
    "weights all 7": { weights: [7, 7] },
    "weights squared": { weights: [1, 1e3], options: { edgeWeightPower: 2 } },
    "weights cubed": { weights: [1, 100], options: { edgeWeightPower: 3 } },
    "weights, smooth motion": { weights: [1, 1e4], options: { motion: "smooth" } },
    "weights, handed back": { weights: [1, 1e4], back: 8 },
    "every option": {
      weights: [0.1, 1e4],
      options: { motion: "smooth", clusterSeparation: 0.7, gravityGrows: false, hubs: "outside", edgeWeightPower: 2, theta: 0.5 },
    },
  } as Record<string, Partial<Graph>>).map(([name, graph]) => ({ name, nodes: 1_000, count: 4_000, clustered: true, ...graph })),
  { name: "every level of 300 nodes", nodes: 300, count: 900, from: 1 },
  { name: "every node on one spot", nodes: 1_000, count: 4_000, start: 10 },
  { name: "half the nodes on one spot", nodes: 1_000, count: 4_000, start: 5 },
  { name: "5 nodes", nodes: 5, count: 6, from: 1 },
  ...Object.entries({
    "uniform-1000": {},
    "uniform-1000, levels handed back half-way": { back: 8 },
    "clustered-9001": { nodes: 9_001, count: 36_004, clustered: true },
    "uniform-20000": { nodes: 20_000, count: 80_000 },
    "a star of 2,000 leaves": { nodes: 2_001, count: 2_000, star: true, from: 1 },
    "every level of 300 nodes": { nodes: 300, count: 900, from: 1 },
    "5 nodes": { nodes: 5, count: 6, from: 1 },
  } as Record<string, Partial<Graph>>).map(([name, graph]) => ({ name: `multilevel: ${name}`, nodes: 1_000, count: 4_000, options: { preset: "multilevel" }, ...graph })),
  ...Object.entries({
    "uniform-1000": {},
    "uniform-1000, levels handed back half-way": { back: 8 },
    "clustered-9001": { nodes: 9_001, count: 36_004, clustered: true },
    "uniform-20000": { nodes: 20_000, count: 80_000 },
    "constant gravity": { options: { gravityGrows: false } },
    "theta 0": { options: { theta: 0 } },
    "theta 2": { options: { theta: 2 } },
    "smooth motion": { options: { motion: "smooth" } },
    "cluster separation 1": { clustered: true, options: { clusterSeparation: 1 } },
    "weights 1 to 100": { weights: [1, 100] },
    "weights, handed back": { weights: [1, 1e4], back: 8 },
    "every option": {
      clustered: true,
      weights: [0.1, 1e4],
      options: { motion: "smooth", clusterSeparation: 0.7, gravityGrows: false, hubs: "outside", edgeWeightPower: 2, theta: 0.5 },
    },
    "a star of 2,000 leaves": { nodes: 2_001, count: 2_000, star: true, from: 1 },
    "every level of 300 nodes": { nodes: 300, count: 900, from: 1 },
    "5 nodes": { nodes: 5, count: 6, from: 1 },
    "every node on one spot": { start: 10 },
    "half the nodes on one spot": { start: 5 },
    "a flat start": { start: 0, flat: 2 },
    "a start on a line": { start: 0, flat: 1 },
    "multilevel: uniform-1000": { options: { preset: "multilevel" } },
    "multilevel: uniform-1000, levels handed back half-way": { options: { preset: "multilevel" }, back: 8 },
    "multilevel: clustered-9001": { nodes: 9_001, count: 36_004, clustered: true, options: { preset: "multilevel" } },
    "multilevel: a star of 2,000 leaves": { nodes: 2_001, count: 2_000, star: true, from: 1, options: { preset: "multilevel" } },
  } as Record<string, Partial<Graph>>).map(([name, graph]) => ({ name: `3D: ${name}`, nodes: 1_000, count: 4_000, ...graph, options: { ...graph.options, dimensions: 3 } })),
  ...[2, 3].flatMap((dimensions) =>
    Object.entries({
      "uniform-1000": {},
      "uniform-1000, handed back on the way": { back: 100 },
      "clustered-9001": { nodes: 9_001, count: 36_004, clustered: true },
      "uniform-20000": { nodes: 20_000, count: 80_000 },
      // Past 20,000 nodes the last rounds draw pivots of their own, each a job of its own
      "uniform-30000": { nodes: 30_000, count: 120_000 },
      "a star of 2,000 leaves": { nodes: 2_001, count: 2_000, star: true },
      "a budget below one round": { options: { budget: 20_000 } },
      "a budget of three rounds": { options: { budget: 200_000 } },
    } as Record<string, Partial<Graph>>).map(([name, graph]) => ({
      name: `stress in ${dimensions}D: ${name}`, nodes: 1_000, count: 4_000, ...graph, options: { preset: "stress", ...graph.options, dimensions },
    })),
  ),
];

const server = createServer((req, res) => {
  const [, root, ...rest] = decodeURIComponent(req.url!.split("?")[0]).split("/");
  try {
    const path = normalize(join(ROOTS[root], ...rest));
    if (!path.startsWith(normalize(join(ROOTS[root], "/")))) throw new Error("outside");
    const body = readFileSync(path);
    res.writeHead(200, { "content-type": TYPES[extname(rest.at(-1)!)] ?? "application/octet-stream" }).end(body);
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
const { port } = server.address() as { port: number };

const executablePath = value("--browser");
const browser = has("--firefox")
  ? // Without a window Firefox has no adapter
    await firefox.launch({ headless: false, executablePath, firefoxUserPrefs: { "dom.webgpu.enabled": true } })
  : await chromium.launch({
      ...(executablePath ? { executablePath } : { channel: "chromium" }),
      args: ["--enable-unsafe-webgpu", ...(has("--software") ? ["--use-webgpu-adapter=swiftshader"] : [])],
    });
let failed = 0, checked = false;
try {
  const page = await browser.newPage();
  page.on("pageerror", (e) => console.log(`page: ${e.message}`));
  page.on("console", (m) => m.type() === "error" && console.log(`page: ${m.text()}`));
  await page.goto(`http://127.0.0.1:${port}/page/page.html`);
  await page.waitForFunction("window.ready", undefined, { timeout: 30_000 });
  const adapter = await page.evaluate((low) => (window as any).open_(low ? { adapter: "low-power" } : undefined), has("--low-power"));
  console.log(`adapter: ${adapter ?? "none"}`);
  checked = !!adapter;
  if (adapter) {
    for (const name of names.filter((name) => name !== "device" && !GRAPHS.some((g) => g.name.includes(name)))) {
      failed++;
      console.log(`FAIL  no graph is named ${name}`);
    }
    for (const graph of GRAPHS.filter((g) => !names.length || names.some((name) => g.name.includes(name)))) {
      const { here, there, levels } = await page.evaluate((g) => (window as any).run(g), graph);
      // The finest level too
      const all = levels.at(-1)?.nodes === graph.nodes && levels.every((l: any) => l.iterations > 0);
      const ok = all && here.hash === there.hash && here.chosen === there.chosen;
      failed += ok ? 0 : 1;
      const ran = levels.map((l: any) => `${l.nodes}:${l.iterations ?? `failed ${l.failed}`}`).join(" ");
      console.log(`${ok ? "ok  " : "FAIL"}  ${graph.name}  cpu ${here.hash}  gpu ${there.hash}  levels ${ran}`);
      if (here.chosen !== there.chosen) console.log(`      ${here.chosen}\n      ${there.chosen}`);
    }
    if (!names.length || names.includes("device")) {
      // Chrome on Windows gives the fast GPU whatever it is asked for, so under --low-power the adapter itself says whether
      // `auto` should use it; before device(), which replaces `wake`
      const quick = !has("--low-power") || (await page.evaluate(() => (window as any).quick()));
      for (const [what, ok, got] of await page.evaluate(() => (window as any).device())) {
        failed += ok ? 0 : 1;
        console.log(`${ok ? "ok  " : "FAIL"}  device: ${what}${ok ? "" : ` (${got})`}`);
      }
      // The first run of a fresh page under auto, with WebGPU and without
      const fresh = async (gpu: boolean, nodes: number, slow = false): Promise<{ ran: string; asked: boolean }> => {
        const page = await browser.newPage();
        if (!gpu) await page.addInitScript(() => Object.defineProperty(Navigator.prototype, "gpu", { get: () => undefined }));
        let asked = false;
        await page.exposeFunction("adapterAsked", () => void (asked = true));
        await page.addInitScript((low) => {
          const { GPU } = globalThis as any;
          const request = GPU?.prototype.requestAdapter;
          if (request) GPU.prototype.requestAdapter = function (options: object) {
            (window as any).adapterAsked();
            return request.call(this, low ? { ...options, powerPreference: "low-power" } : options);
          };
        }, has("--low-power"));
        await page.goto(`http://127.0.0.1:${port}/page/page.html`);
        await page.waitForFunction("window.ready", undefined, { timeout: 30_000 });
        const ran = await page.evaluate(([n, slow]) => (window as any).auto(n, slow), [nodes, slow] as const);
        await page.close();
        return { ran, asked };
      };
      const say = (what: string, ok: boolean, { ran }: { ran: string }): void => {
        failed += ok ? 0 : 1;
        console.log(`${ok ? "ok  " : "FAIL"}  device: ${what} (${ran})`);
      };
      const without = await fresh(false, 3_000), small = await fresh(true, 1_000);
      say("auto without WebGPU runs on the CPU", without.ran === "cpu, unavailable", without);
      say("auto on a small graph opens no GPU", small.ran === "cpu, size" && !small.asked, small);
      // A software GPU is too slow for auto
      if (!has("--software")) {
        const joined = await fresh(true, 4_000, true);
        const ran = quick === undefined ? "unmeasured" : quick ? "gpu, speed" : "cpu, speed";
        say("the GPU joins a run that began while it opened, if fast enough", joined.ran === ran && joined.asked, joined);
      }
    }
  } else if (!has("--allow-none")) failed++;
} finally {
  await browser.close();
  server.close();
}
console.log(failed ? `${failed} failed` : checked ? "ok: the same bytes on the GPU" : "no WebGPU adapter: nothing checked");
process.exitCode = failed ? 1 : 0;
