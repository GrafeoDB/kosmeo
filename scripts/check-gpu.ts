// Checks that `classic`'s levels give the same bytes on the GPU as on the CPU: lays out a few graphs both ways in a
// browser, every level from 200 nodes on the GPU. Prints the adapter; without one it fails, unless --allow-none.
// Run after build-wasm: node scripts/check-gpu.ts [--firefox] [--low-power] [--software] [--allow-none]
// [--browser=PATH] [--pkg=DIR] [NAME]
import { createServer } from "node:http";
import { readFileSync } from "node:fs";
import { extname, join, normalize } from "node:path";
import { chromium, firefox } from "playwright";

const args = process.argv.slice(2);
const has = (flag: string): boolean => args.includes(flag);
const value = (flag: string): string | undefined => args.find((a) => a.startsWith(`${flag}=`))?.slice(flag.length + 1);
const only = args.find((a) => !a.startsWith("--")) ?? "";
const ROOT = join(import.meta.dirname, "..");
const TYPES: Record<string, string> = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm" };
const ROOTS: Record<string, string> = { pkg: value("--pkg") ?? join(ROOT, "crates/bindings/wasm/pkg"), page: join(ROOT, "scripts/gpu") };

type Graph = { name: string; nodes: number; count: number; clustered?: boolean; from?: number; back?: number; options?: object };
const GRAPHS: Graph[] = [
  { name: "uniform-1000", nodes: 1_000, count: 4_000 },
  { name: "uniform-1000, levels handed back half-way", nodes: 1_000, count: 4_000, back: 8 },
  { name: "clustered-9001", nodes: 9_001, count: 36_004, clustered: true },
  { name: "uniform-20000", nodes: 20_000, count: 80_000 },
];

const server = createServer((req, res) => {
  const [, root, ...rest] = decodeURIComponent(req.url!.split("?")[0]).split("/");
  try {
    const body = readFileSync(normalize(join(ROOTS[root], ...rest)));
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
let failed = 0;
try {
  const page = await browser.newPage();
  page.on("pageerror", (e) => console.log(`page: ${e.message}`));
  page.on("console", (m) => m.type() === "error" && console.log(`page: ${m.text()}`));
  await page.goto(`http://127.0.0.1:${port}/page/page.html`);
  await page.waitForFunction("window.ready", undefined, { timeout: 30_000 });
  const adapter = await page.evaluate((low) => (window as any).open_(low ? { adapter: "low-power" } : undefined), has("--low-power"));
  console.log(`adapter: ${adapter ?? "none"}`);
  if (adapter) {
    for (const graph of GRAPHS.filter((g) => g.name.includes(only))) {
      const { here, there, levels } = await page.evaluate((g) => (window as any).run(g), graph);
      // The finest level too
      const all = levels.at(-1)?.nodes === graph.nodes && levels.every((l: any) => l.iterations > 0);
      const ok = all && here.hash === there.hash && here.chosen === there.chosen;
      failed += ok ? 0 : 1;
      const ran = levels.map((l: any) => `${l.nodes}:${l.iterations ?? `failed ${l.failed}`}`).join(" ");
      console.log(`${ok ? "ok  " : "FAIL"}  ${graph.name}  cpu ${here.hash}  gpu ${there.hash}  levels ${ran}`);
      if (here.chosen !== there.chosen) console.log(`      ${here.chosen}\n      ${there.chosen}`);
    }
  } else if (!has("--allow-none")) failed++;
} finally {
  await browser.close();
  server.close();
}
console.log(failed ? `${failed} failed` : "ok: the same bytes on the GPU");
process.exitCode = failed ? 1 : 0;
