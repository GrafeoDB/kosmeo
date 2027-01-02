// The whole benchmark: builds what it runs, writes the graphs, times every cell of matrix.ts one at a time, scores every
// drawing with kosmeo's measures, and writes results.json and one table per family.
//   npm run bench              the real run, into results/
//   npm run trial              a short one, into out/trial/
// With --only family,... --env browser,... --sizes 100,... a part of either; --no-build keeps the last builds.
import { execFile, execFileSync, spawnSync } from "node:child_process";
import { copyFileSync, createReadStream, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { cpus, platform, release, totalmem } from "node:os";
import { extname, join, resolve, sep } from "node:path";
import { parseArgs } from "node:util";
import { build } from "esbuild";
import { chromium, type Browser } from "playwright";
import { dot, dotPositions, LIBRARIES } from "./js/layouts.ts";
import { ENVIRONMENTS, FAMILIES, graphsOf, REAL_RUN, TRIAL, type Environment } from "./matrix.ts";
import { table, type Cell } from "./table.ts";

const { values: given } = parseArgs({
  options: {
    trial: { type: "boolean", default: false },
    only: { type: "string" },
    env: { type: "string" },
    sizes: { type: "string" },
    "no-build": { type: "boolean", default: false },
  },
});
const mode = { ...(given.trial ? TRIAL : REAL_RUN) };
if (given.sizes) {
  mode.sizes = mode.shapeSizes = given.sizes.split(",").map(Number);
  mode.largeSizes = [];
}
const families = FAMILIES.filter((f) => !given.only || given.only.split(",").includes(f.name));
const environments = ENVIRONMENTS.filter((e) => !given.env || given.env.split(",").includes(e));
if (!families.length || !environments.length) throw new Error("--only or --env names nothing in matrix.ts");

const HERE = import.meta.dirname;
const ROOT = resolve(HERE, "..");
const WORK = join(HERE, "out", given.trial ? "trial" : "real");
const OUT = given.trial ? WORK : join(HERE, "results");
const GRAPHS = join(WORK, "graphs");
const exe = platform() === "win32" ? ".exe" : "";
const rust = (name: string) => join(HERE, "rust/target/release", name + exe);
/** The OGDF program, built only for a run that needs it: compiling OGDF is long work the first time. */
const OGDF = join(HERE, "ogdf/build/bin", `ogdf_layout${exe}`);
const needsOgdf = environments.includes("native") && families.some((f) => f.rivals.native.some((r) => r.startsWith("OGDF ")));
const PYTHON = join(HERE, platform() === "win32" ? "python/.venv/Scripts/python.exe" : "python/.venv/bin/python");
rmSync(WORK, { recursive: true, force: true });
for (const dir of [GRAPHS, join(WORK, "positions"), join(WORK, "page"), OUT]) mkdirSync(dir, { recursive: true });

const sh = (command: string, args: string[], cwd = HERE) => execFileSync(command, args, { cwd, stdio: "inherit" });
const bash = platform() === "win32" ? join(process.env.ProgramFiles ?? "C:/Program Files", "Git/bin/bash.exe") : "bash";
if (!given["no-build"]) {
  sh(bash, ["scripts/engine-fresh.sh"], ROOT);
  sh("cargo", ["build", "--release", "--locked", "--manifest-path", "rust/Cargo.toml"]);
  if (needsOgdf) {
    sh("cmake", ["-S", "ogdf", "-B", "ogdf/build"]);
    sh("cmake", ["--build", "ogdf/build", "--config", "Release", "--target", "ogdf_layout", "--parallel", `${cpus().length}`]);
  }
  // --reinstall-package: uv would keep a wheel built from an older engine of the same version
  sh("uv", ["sync", "--locked", "--project", "python", "--reinstall-package", "kosmeo"]);
}

// ---- The graphs

const wanted = [...new Set(families.flatMap((family) => graphsOf(family, mode)))];
execFileSync(rust("graphs"), [join(ROOT, "examples"), GRAPHS, ...wanted]);
const graphs = new Map(
  wanted.map((name) => {
    const { nodes, edges, groups } = JSON.parse(readFileSync(join(GRAPHS, `${name}.json`), "utf8"));
    return [name, { nodes: nodes as number, edges: Uint32Array.from(edges), groups: groups as number[] | undefined }];
  }),
);
// Two nodes: a native program's start-up, reading and writing included
writeFileSync(join(GRAPHS, "empty.json"), JSON.stringify({ nodes: 2, edges: [0, 1] }));
const empty = { nodes: 2, edges: Uint32Array.of(0, 1) };

// ---- The environments: each runs one cell and leaves its drawings in files

interface Request {
  library: string;
  dims: 2 | 3;
  graph: string;
  /** Where the drawings go: `${out}.${i}.bin`. */
  out: string;
  budgetMs?: number;
}
type Timed = Partial<Cell> & { warmMs: number[]; runs: number };

/** A program's last line as JSON, killed after the mode's time. */
function child(command: string, args: string[], timeout = mode.timeoutMs): Promise<Timed> {
  return new Promise((done, fail) => {
    execFile(command, args, { timeout, killSignal: "SIGKILL", maxBuffer: 2 ** 28 }, (error, stdout, stderr) => {
      if (error?.killed) fail(new Error("timeout"));
      else if (error) fail(new Error(stderr.trim().split("\n").at(-1) || error.message));
      else done(JSON.parse(stdout.trimEnd().split("\n").at(-1)!));
    });
  });
}
const specOf = ({ library, dims, budgetMs }: Request) =>
  JSON.stringify({ library, dims, budgetMs, repeats: mode.repeats, enoughMs: mode.enoughMs });

const inNode = async (r: Request) => {
  const timed = await child(process.execPath, [join(HERE, "js/node.ts"), join(GRAPHS, `${r.graph}.json`), specOf(r), r.out]);
  return { ...timed, memoryMb: timed.peakMb as number };
};
const inPython = async (r: Request) => {
  const timed = await child(PYTHON, [join(HERE, "python/cell.py"), join(GRAPHS, `${r.graph}.json`), specOf(r), r.out]);
  return { ...timed, memoryMb: timed.peakMb as number };
};

/** The native programs: the command for one run, and how its output becomes a position file (`read`, where needed). */
interface Native {
  settings: string;
  command(graph: string, out: string, dims: number, seed: number): string[];
  read?(graph: string, out: string, dims: number): void;
}
const program = (bin: string, layout: string, settings: string): Native => ({
  settings,
  command: (graph, out, dims, seed) => [rust(bin), join(GRAPHS, `${graph}.json`), `${out}.bin`, layout, `${dims}`, `${seed}`],
});
const ogdf = (layout: string, settings: string): Native => ({
  settings: `${settings}, defaults; nodes 14 wide; one thread`,
  command: (graph, out, dims, seed) => [OGDF, join(GRAPHS, `${graph}.json`), `${out}.bin`, layout, `${dims}`, `${seed}`],
});
const graphviz = (engine: string, more = "", clusters = false): Native => ({
  settings: `${engine}, ${clusters ? "a cluster per group, " : ""}${more ? `${more}, ` : ""}defaults; edges not routed; nodes 14 pt wide`,
  command(graph, out, dims, seed) {
    writeFileSync(`${out}.gv`, dot(graphs.get(graph) ?? empty, dims, seed, more, clusters));
    return [engine, "-Tdot", `-o${out}.dot`, `${out}.gv`];
  },
  read: (graph, out, dims) => writeFileSync(`${out}.bin`, dotPositions(graphs.get(graph)!, dims, readFileSync(`${out}.dot`, "utf8"))),
});
const NATIVE: Record<string, Native> = {
  ...Object.fromEntries(
    ["kosmeo", "classic", "multilevel", "stress", "springs", "layered", "tree", "radial", "balloon", "circle", "focus", "grouped"].map((p) => [
      `kosmeo ${p}`,
      program("layout", p, `preset ${p}, defaults; measures off, as no other library takes them; one thread`),
    ]),
  ),
  "kosmeo plain tree": program("layout", "plain tree", "preset tree, tidy, without rows of subtrees or stacked leaves; measures off; one thread"),
  "Graphviz sfdp": graphviz("sfdp"),
  "Graphviz fdp": graphviz("fdp"),
  "Graphviz fdp with clusters": graphviz("fdp", "", true),
  "Graphviz neato": graphviz("neato"),
  "Graphviz neato without overlaps": graphviz("neato", "overlap=false"),
  "Graphviz neato SGD": graphviz("neato", "mode=sgd"),
  "Graphviz dot": graphviz("dot"),
  "Graphviz twopi": graphviz("twopi"),
  "Graphviz circo": graphviz("circo"),
  "OGDF balloon": ogdf("balloon", "BalloonLayout"),
  "OGDF circular": ogdf("circular", "CircularLayout"),
  "OGDF radial tree": ogdf("radial tree", "RadialTreeLayout"),
  "egraph ForceAtlas2": program("egraph", "forceatlas2", "ForceAtlas2Solver from PivotMDS, defaults"),
  "egraph full SGD": program("egraph", "full-sgd", "SgdSolver::full from PivotMDS, defaults"),
  "egraph sparse SGD": program("egraph", "sparse-sgd", "SgdSolver::ortmann_sparse_stress from PivotMDS, defaults"),
};
const inNative = async (r: Request) => {
  const native = NATIVE[r.library];
  const outs = Array.from({ length: mode.repeats }, (_, i) => `${r.out}.${i}`);
  const spec = {
    commands: outs.map((out, i) => native.command(r.graph, out, r.dims, i + 1)),
    empty: native.command("empty", join(WORK, "empty"), r.dims, 1),
    enoughMs: mode.enoughMs,
    timeoutMs: mode.timeoutMs,
  };
  const specFile = `${r.out}.json`;
  writeFileSync(specFile, JSON.stringify(spec));
  // native.py keeps the time itself, so it can end the program it started; this is the net under it
  const timed = await child(PYTHON, [join(HERE, "python/native.py"), specFile], mode.timeoutMs * 2 + 60_000);
  if (timed.late) throw new Error("timeout");
  for (const out of outs.slice(0, timed.runs)) native.read?.(r.graph, out, r.dims);
  return { ...timed, memoryMb: timed.peakMb as number };
};

let browser: Browser | undefined;
const server = createServer((request, response) => {
  const path = resolve(WORK, `.${decodeURIComponent(new URL(request.url!, "http://localhost").pathname)}`);
  // Isolated, so performance.now() counts in microseconds
  const headers = { "Cross-Origin-Opener-Policy": "same-origin", "Cross-Origin-Embedder-Policy": "require-corp" };
  if (!path.startsWith(WORK + sep) || !existsSync(path)) return void response.writeHead(404).end();
  const types: Record<string, string> = { ".html": "text/html", ".js": "text/javascript", ".json": "application/json", ".wasm": "application/wasm" };
  response.writeHead(200, { ...headers, "Content-Type": types[extname(path)] ?? "application/octet-stream" });
  createReadStream(path).pipe(response);
});
if (environments.includes("browser")) {
  await build({
    entryPoints: { bench: join(HERE, "js/page.ts") },
    outdir: join(WORK, "page"),
    bundle: true,
    splitting: true,
    format: "esm",
    platform: "browser",
    target: "es2023",
    minify: true,
    define: { global: "globalThis" },
    // elkjs's bundle asks for a Node worker it falls back from
    external: ["web-worker"],
    logLevel: "error",
  });
  // egraph fetches its module from beside its script
  copyFileSync(join(HERE, "node_modules/egraph/pkg/egraph_wasm_bg.wasm"), join(WORK, "page/egraph_wasm_bg.wasm"));
  writeFileSync(join(WORK, "page/index.html"), '<!doctype html><title>bench</title><script type="module" src="bench.js"></script>');
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
}
const inBrowser = async (r: Request) => {
  browser ??= await chromium.launch({ args: ["--enable-precise-memory-info"] });
  const origin = `http://127.0.0.1:${(server.address() as { port: number }).port}`;
  // A context of its own, so a page of its own process: the first run is a cold one
  const context = await browser.newContext();
  // Nothing but the harness's own files: no library may reach the network
  await context.route("**", (route) => (route.request().url().startsWith(origin) ? route.continue() : route.abort()));
  const page = await context.newPage();
  let timer: NodeJS.Timeout | undefined;
  try {
    await page.goto(`${origin}/page/index.html`);
    await page.waitForFunction(() => "bench" in globalThis);
    const work = page.evaluate(([file, spec]) => (globalThis as any).bench(file, JSON.parse(spec)), [`/graphs/${r.graph}.json`, specOf(r)]);
    const late = new Promise<never>((_, fail) => (timer = setTimeout(() => fail(new Error("timeout")), mode.timeoutMs)));
    const { positions, ...timed } = await Promise.race([work, late]);
    positions.forEach((p: number[], i: number) => writeFileSync(`${r.out}.${i}.bin`, Float32Array.from(p)));
    await context.close();
    return { ...timed, runs: positions.length, memoryMb: timed.wasmMb + timed.heapMb };
  } catch (error) {
    // A page still busy can't be closed: the next cell gets a new browser
    const dead = browser;
    browser = undefined;
    dead.close().catch(() => {});
    throw error;
  } finally {
    clearTimeout(timer);
  }
};
const RUN: Record<Environment, (r: Request) => Promise<Timed>> = { browser: inBrowser, node: inNode, native: inNative, python: inPython };

// ---- The cells, one at a time

const median = (values: number[]) => {
  const sorted = values.toSorted((a, b) => a - b);
  const mid = sorted.length >> 1;
  return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
};
const settings = (environment: Environment, library: string) =>
  environment === "native" ? NATIVE[library].settings : environment === "python" ? undefined : LIBRARIES[library].settings;

const started = new Date();
const loadBefore = await busy();
if (loadBefore > 0.1) console.warn(`The processor is ${Math.round(loadBefore * 100)} % busy: these times are no basis for a claim.`);
const cells: Cell[] = [];
const jobs: { cell: Cell; graph: string; positions: string; dims: number }[] = [];
for (const family of families) {
  for (const environment of environments) {
    const rivals = family.rivals[environment === "browser" || environment === "node" ? "javascript" : environment];
    const layouts = [...family.presets.map((p) => `kosmeo ${p}`), ...rivals];
    // A layout that ran out of time or memory on a graph isn't tried on a larger one of its kind
    const gaveUp = new Map<string, string>();
    for (const graph of graphsOf(family, mode)) {
      const { nodes, edges } = graphs.get(graph)!;
      const kind = graph.replace(/-\d+$/, "");
      const times = new Map<string, number>();
      const one = async (layout: string, matchedTo?: string) => {
        const cell: Cell = {
          family: family.name, environment, graph, nodes, edges: edges.length / 2, layout, matchedTo,
          status: "ok", settings: settings(environment, layout),
        };
        cells.push(cell);
        const before = gaveUp.get(`${layout} ${kind}`);
        if (before) return void Object.assign(cell, { status: "skipped", note: `not run: ${before}` });
        const out = join(WORK, "positions", `${cells.length}`);
        try {
          const timed = await RUN[environment]({ library: layout, dims: family.dims, graph, out, budgetMs: matchedTo && times.get(matchedTo) });
          // A run too long to repeat is its cold one
          Object.assign(cell, timed, { ms: median(timed.warmMs.length ? timed.warmMs : [timed.coldMs!]) });
          for (let i = 0; i < timed.runs; i++) jobs.push({ cell, graph: join(GRAPHS, `${graph}.json`), positions: `${out}.${i}.bin`, dims: family.dims });
          if (layout.startsWith("kosmeo ")) times.set(layout.slice(7), cell.ms!);
        } catch (error) {
          const late = (error as Error).message === "timeout";
          const note = late ? `over ${mode.timeoutMs / 1000} s` : `failed: ${(error as Error).message.split("\n")[0].slice(0, 120)}`;
          Object.assign(cell, { status: late ? "timeout" : "failed", note });
          if (!matchedTo) gaveUp.set(`${layout} ${kind}`, `${note} on ${graph}`);
        }
        console.log(`${family.name} ${environment} ${graph} ${layout}${matchedTo ? ` (${matchedTo}'s time)` : ""}: ${cell.ms?.toFixed(1) ?? cell.note}${cell.ms ? " ms" : ""}`);
      };
      for (const layout of layouts) await one(layout.replace("*", ""));
      for (const layout of rivals.filter((r) => r.endsWith("*")))
        for (const preset of family.presets) if (times.has(preset)) await one(layout.slice(0, -1), preset);
    }
  }
}
const chromiumVersion = browser?.version();
await browser?.close();
server.close();
const loadAfter = await busy();

// ---- The scores: one program for every drawing

// Kept before scoring: a run this long isn't lost to what comes after it
writeFileSync(join(WORK, "cells.json"), JSON.stringify(cells));
const manifest = join(WORK, "manifest.json");
writeFileSync(manifest, JSON.stringify(jobs.map(({ graph, positions, dims }) => ({ graph, positions, dims }))));
const scores: (Record<string, number> | null)[] = JSON.parse(execFileSync(rust("score"), [manifest], { maxBuffer: 2 ** 28, encoding: "utf8" }));
for (const cell of cells) {
  const own = scores.filter((_, i) => jobs[i].cell === cell);
  if (own.length === 0) continue;
  if (own.includes(null)) {
    Object.assign(cell, { status: "failed", note: "returned positions that aren't numbers" });
    continue;
  }
  cell.scores = own;
  const overlaps = families.find((f) => f.name === cell.family)!.overlaps;
  const middle = (key: string) => median(own.map((s) => s![key]));
  Object.assign(cell, { crossings: middle("crossings"), stress: middle("stress"), overlaps: middle(overlaps), spread: middle("spread"), overlapsEdge: middle("overlaps_edge") });
}

// ---- The results

const said = (command: string, args: string[]) => {
  const { stdout, stderr } = spawnSync(command, args, { cwd: HERE, encoding: "utf8" });
  return `${stdout ?? ""}${stderr ?? ""}`.trim();
};
const meta = {
  trial: given.trial,
  started: started.toISOString(),
  commit: said("git", ["rev-parse", "HEAD"]) + (said("git", ["status", "--porcelain"]) ? " with changes" : ""),
  machine: { processor: cpus()[0].model.trim(), threads: cpus().length, memoryGb: Math.round(totalmem() / 2 ** 30), system: `${platform()} ${release()}` },
  /** The share of the processor in use before and after the run, by anything. */
  busy: { before: loadBefore, after: loadAfter },
  versions: {
    node: process.version,
    chromium: chromiumVersion,
    rust: said("rustc", ["--version"]),
    graphviz: environments.includes("native") ? said("dot", ["-V"]) : undefined,
    ogdf: needsOgdf ? /^# (\S+), by its commit/m.exec(readFileSync(join(HERE, "ogdf/CMakeLists.txt"), "utf8"))?.[1] : undefined,
    npm: JSON.parse(readFileSync(join(HERE, "package.json"), "utf8")).dependencies,
    python: environments.includes("python") ? JSON.parse(said(PYTHON, ["python/cell.py", "--versions"])) : undefined,
    crates: { "egraph-rs": /name = "egraph-rs"\nversion = "([^"]+)"/.exec(readFileSync(join(HERE, "rust/Cargo.lock"), "utf8").replaceAll("\r", ""))?.[1] },
  },
  mode,
};
writeFileSync(join(OUT, "results.json"), `${JSON.stringify({ meta, cells }, null, 1)}\n`);
const { machine, versions } = meta;
const lines = [
  `Machine: ${machine.processor}, ${machine.threads} threads, ${machine.memoryGb} GB, ${machine.system}; ${Math.round(loadBefore * 100)} % busy before the run, ${Math.round(loadAfter * 100)} % after.`,
  `Commit ${meta.commit}, ${meta.started}.`,
  `Versions: Node ${versions.node}, ${[
    versions.chromium && `Chromium ${versions.chromium}`,
    versions.rust,
    versions.graphviz,
    versions.ogdf && `OGDF ${versions.ogdf}`,
    `npm ${Object.entries(versions.npm).map(([k, v]) => `${k} ${v}`).join(", ")}`,
    versions.python && `Python ${Object.entries(versions.python).map(([k, v]) => `${k} ${v}`).join(", ")}`,
  ].filter(Boolean).join("; ")}.`,
  `Up to ${mode.repeats} warm runs, each with its own seed, until ${mode.enoughMs / 1000} s; the median is shown. Cells end after ${mode.timeoutMs / 1000} s.`,
  "What the columns mean and how time is matched: the README beside run.ts.",
];
for (const family of families)
  writeFileSync(join(OUT, `${family.name}.md`), table(family.name, cells.filter((c) => c.family === family.name), { trial: given.trial, lines }));
console.log(`\nWritten to ${OUT}`);
process.exit(0);

/** The share of the processor in use over two seconds. */
async function busy(): Promise<number> {
  const read = () => cpus().map(({ times }) => [times.idle, Object.values(times).reduce((a, b) => a + b, 0)]);
  const before = read();
  await new Promise((done) => setTimeout(done, 2000));
  const after = read();
  const sum = (k: number) => after.reduce((total, now, i) => total + now[k] - before[i][k], 0);
  return 1 - sum(0) / Math.max(sum(1), 1);
}
