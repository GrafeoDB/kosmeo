// Checks what bundlers make of the `kosmeo` entry (scripts/bundlers/page.js) through the package's "browser"
// condition: no module inlined as base64 in any chunk, the plain-JS fallback in a chunk of its own, and the
// WebAssembly module as a .wasm file (Vite and webpack emit it; esbuild leaves `new URL(..., import.meta.url)` as it
// is, so its page gets the file copied beside the bundle, as the quickstart says). Each build is then served and opened
// in Chromium: the page lays out on the WASM build and never fetches the fallback chunk.
// Run after the engine build and npm ci: node scripts/check-bundlers.ts
import { createServer } from "node:http";
import { copyFileSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, extname, join } from "node:path";
import { createRequire } from "node:module";
import { build as vite } from "vite";
import { build as esbuild } from "esbuild";
import webpack from "webpack";
import { chromium, type Browser } from "playwright";

const PAGE = join(import.meta.dirname, "bundlers");
// base64 of the module's first bytes ("\0asm"): a module inlined as base64, which the asset form never carries
const INLINED = "AGFzbQ";
// The plain-JS build is megabytes; every other chunk of this page is far smaller
const FALLBACK_BYTES = 2_000_000;
const TYPES: Record<string, string> = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm" };

const failures: string[] = [];
const check = (name: string, ok: boolean, detail = "") => ok || failures.push(`${name}${detail ? `: ${detail}` : ""}`);

function files(dir: string): string[] {
  return readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((f) => f.isFile())
    .map((f) => join(f.parentPath, f.name));
}

// The checks on what a bundler wrote; returns the fallback chunk's path in the page
function inspect(bundler: string, out: string): string | undefined {
  const all = files(out);
  const wasm = all.filter((f) => f.endsWith(".wasm"));
  check(`${bundler} has the module as one .wasm file`, wasm.length === 1, `${wasm.length} found`);
  const js = all.filter((f) => f.endsWith(".js"));
  const inlined = js.filter((f) => readFileSync(f, "latin1").includes(INLINED));
  check(`${bundler} inlines no module as base64`, inlined.length === 0, inlined.join(", "));
  const large = js.filter((f) => statSync(f).size > FALLBACK_BYTES);
  check(`${bundler} puts the JS fallback in one chunk of its own`, large.length === 1 && js.length > 1, `${large.length} large of ${js.length}`);
  return large[0] && "/" + large[0].slice(out.length + 1).replaceAll("\\", "/");
}

// Serves `out` and opens it: the page must lay out on the WASM build, fetch the .wasm and never the fallback chunk
async function open(browser: Browser, bundler: string, out: string, fallback: string | undefined) {
  const server = createServer((req, res) => {
    const path = join(out, req.url === "/" ? "index.html" : decodeURIComponent(req.url!.split("?")[0]));
    try {
      res.writeHead(200, { "content-type": TYPES[extname(path)] ?? "application/octet-stream" }).end(readFileSync(path));
    } catch {
      res.writeHead(404).end();
    }
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  const page = await browser.newPage();
  try {
    const fetched: string[] = [];
    page.on("request", (r) => fetched.push(new URL(r.url()).pathname));
    await page.goto(`http://127.0.0.1:${(server.address() as { port: number }).port}/`);
    const result = await page
      .waitForFunction(() => (globalThis as any).kosmeoResult, null, { timeout: 30_000 })
      .then((h) => h.jsonValue())
      .catch((e) => ({ error: String(e) }));
    check(`${bundler} page lays out on the WASM build`, result.backend === "wasm" && result.positions?.length === 6, JSON.stringify(result));
    check(`${bundler} page fetches the .wasm file`, fetched.some((p) => p.endsWith(".wasm")), fetched.join(" "));
    check(`${bundler} page never fetches the JS fallback`, !!fallback && !fetched.includes(fallback), `${fallback} in ${fetched.join(" ")}`);
  } finally {
    await page.close();
    server.close();
  }
}

const BUILDS: Record<string, (out: string) => Promise<void>> = {
  vite: async (out) => {
    await vite({ root: PAGE, configFile: false, logLevel: "silent", build: { outDir: out, emptyOutDir: true } });
  },
  esbuild: async (out) => {
    await esbuild({
      entryPoints: [join(PAGE, "page.js")],
      bundle: true,
      splitting: true,
      format: "esm",
      platform: "browser",
      minify: true,
      outdir: out,
      logLevel: "silent",
    });
    // What the quickstart tells esbuild users: node_modules/kosmeo/asset/kosmeo_bg.wasm beside the bundle, where
    // `new URL(..., import.meta.url)` looks (resolving `kosmeo/asset` here takes its `node` condition, not the asset form)
    const asset = join(dirname(createRequire(import.meta.url).resolve("kosmeo/wasm")), "asset", "kosmeo_bg.wasm");
    copyFileSync(asset, join(out, "kosmeo_bg.wasm"));
    writeFileSync(join(out, "index.html"), '<!doctype html><meta charset="utf-8"><script type="module" src="./page.js"></script>');
  },
  webpack: async (out) => {
    const stats = await new Promise<webpack.Stats>((resolve, reject) =>
      webpack(
        { mode: "production", context: PAGE, entry: "./page.js", target: "web", output: { path: out, filename: "page.js" } },
        (error, result) => (error || !result ? reject(error) : resolve(result)),
      ),
    );
    if (stats.hasErrors()) throw new Error(stats.toString("errors-only"));
    writeFileSync(join(out, "index.html"), '<!doctype html><meta charset="utf-8"><script src="./page.js"></script>');
  },
};

const browser = await chromium.launch();
try {
  for (const [bundler, build] of Object.entries(BUILDS)) {
    const out = mkdtempSync(join(tmpdir(), `kosmeo-${bundler}-`));
    try {
      await build(out);
      const fallback = inspect(bundler, out);
      await open(browser, bundler, out, fallback);
    } catch (e) {
      failures.push(`${bundler} failed to build: ${e}`);
    } finally {
      rmSync(out, { recursive: true, force: true });
    }
  }
} finally {
  await browser.close();
}

if (failures.length) {
  console.error(failures.join("\n"));
  process.exit(1);
}
console.log("bundlers: Vite, esbuild and webpack load the asset form, split the fallback out and never fetch it");
