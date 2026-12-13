// Where a layout's time goes in WASM (the 0.4.0 breakdown behind docs/performance.md): per ladder graph, the time to
// build, to step to done and to get the result; the time per force level; the step calls as the runner makes them
// (their median, 95th percentile and longest, which is what a frame waits on); and the CPU profile's self time per
// Rust function. No engine code changes: the profile comes from V8's sampler over the shipped build.
//   cargo run --release -p kosmeo-test-graphs --example ladder -- --write DIR
//   ./scripts/build-wasm.sh && node scripts/where-time-goes.ts DIR [preset] [nodes] [seconds]
// seconds stops the stepping after that long, for runs that take hours (`kosmeo` from 9,000 nodes): the shares hold,
// the totals are then the first part only. Setup and stepping are profiled apart.
// With function names: cargo build --target wasm32-unknown-unknown --profile wasm -p kosmeo-wasm, then
//   wasm-bindgen --target web --keep-debug --out-dir target/where/pkg --out-name kosmeo <the .wasm>, then
//   KOSMEO_PKG=target/where/pkg/kosmeo.js node scripts/where-time-goes.ts ...
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { Session } from "node:inspector/promises";
import { pathToFileURL } from "node:url";

// KOSMEO_PKG names another build of kosmeo.js, such as one wasm-bindgen wrote with --keep-debug, whose function names
// the profile can show; the shipped build carries none
const pkg = process.env.KOSMEO_PKG ? pathToFileURL(process.env.KOSMEO_PKG).href : "../crates/bindings/wasm/pkg/kosmeo.js";
const { default: init, Layout, Options } = await import(pkg);

// The runner's chunking (crates/bindings/wasm/runner.ts): energy chunks double up to 16 moves while under a quarter
// of the slice, force chunks are step(1)
const ENERGY_MOVES = 16;
const SLICE_MS = 6;
const TOP = 12;
// The phases, as patterns over a cleaned function name; the catch-all ones (true) only when no caller has a specific one
const PHASES: [string, RegExp, boolean][] = [
  ["measures (crossing and overlap counts)", /kosmeo_core::measure::/, false],
  ["repulsion (Barnes-Hut walk)", /kosmeo_fixed::tree::.*::repulsion/, false],
  ["tree build (Barnes-Hut)", /kosmeo_fixed::tree::/, false],
  ["coarsening", /coarsen/, false],
  ["projection and separation", /project|separate/, false],
  ["force moves (springs, steps)", /kosmeo_multilevel::(forces|run)::/, false],
  ["energy: start", /kosmeo_energy::start::/, false],
  ["energy term: crossings (edge pairs)", /terms::sums::(edge_pairs|crossings_until)|terms::crossing/, false],
  ["energy term: node on edge", /terms::sums::node_edge|terms::clearance/, false],
  ["energy term: captions", /terms::sums::label|terms::sums::caption/, false],
  ["energy term: node spacing", /terms::sums::node(<|::|$)/, false],
  ["energy term: stress", /terms::(sums::)?stress/, false],
  ["energy term: angles", /terms::angle/, false],
  ["energy term: others", /kosmeo_energy::terms::/, false],
  ["energy: setup (scene, space)", /kosmeo_energy::(scene|space|prepared|weights)/, false],
  ["energy: optimiser", /kosmeo_energy::optimise::/, false],
  ["energy: other", /kosmeo_energy::/, true],
  ["multilevel: other", /kosmeo_multilevel::/, true],
  ["core: other", /kosmeo_core::/, true],
  ["layout setup and API", /kosmeo(_wasm)?::/, true],
];
// Where a sample's work came from: the nearest caller (itself first) these name, for the energy engine. Anchored at the
// start: a generic function's name carries its callers' closure types, so `Scene>::score` turns up inside other names
const ORIGINS: [string, RegExp][] = [
  ["full recount (setup, phase start, scale step)", /^kosmeo_energy::(scene::Scene>::rebuild|terms::sums::Sums>::build)/],
  ["kept move (sums follow)", /^kosmeo_energy::(scene::Scene>::moved|terms::sums::Sums>::moved)/],
  ["move scoring", /^kosmeo_energy::scene::Scene>::score/],
  ["measures", /^kosmeo_core::measure::/],
];
// Drops the crate hashes and the leading < of a method path
const clean = (name: string) => name.replace(/\[[0-9a-f]{16}\]/g, "").replace(/^<+/, "");

type Node = { id: number; callFrame: { functionName: string; url: string }; hitCount: number; children?: number[] };
type Profile = { nodes: Node[]; startTime: number; endTime: number; samples: number[]; timeDeltas: number[] };

// A plain wasm-bindgen build fetches its .wasm beside it, which Node's fetch can't read from disk: hand it the bytes
await init(process.env.KOSMEO_PKG ? { module_or_path: readFileSync(process.env.KOSMEO_PKG.replace(/\.js$/, "_bg.wasm")) } : undefined);
const [dir, preset = "kosmeo", only, seconds]: string[] = process.argv.slice(2);
const limit = seconds === undefined ? Infinity : Number(seconds) * 1000;
if (!(limit > 0)) throw new Error(`seconds must be a number above 0, not ${seconds}`);
// The shipped build names no wasm function, so every engine sample would land in the JS bucket
if (!process.env.KOSMEO_PKG) console.warn("KOSMEO_PKG unset: the shipped build has no function names, so the phases are empty; build a named one (see above)");
const session = new Session();
session.connect();
await session.post("Profiler.enable");
await session.post("Profiler.setSamplingInterval", { interval: 500 });
// NO_PROFILE=1 times the same runs without the sampler, whose own cost on WebAssembly the tables then show
const profiling = !process.env.NO_PROFILE;

const stopProfile = async () =>
  profiling ? ((await session.post("Profiler.stop")) as unknown as { profile: Profile }).profile : { nodes: [], startTime: 0, endTime: 0, samples: [], timeDeltas: [] };
const ms = (v: number) => v.toFixed(v < 10 ? 2 : 0);

// Self time per function, and per phase: each sample's delta goes to the function it landed in, and to the phase
// of the nearest caller (itself first) a specific pattern names, else a catch-all one
function summarise(profile: Profile) {
  const self = new Map<string, number>();
  const phases = new Map<string, number>();
  const origins = new Map<string, number>();
  const byId = new Map(profile.nodes.map((node) => [node.id, node]));
  const parent = new Map<number, number>();
  for (const node of profile.nodes) for (const child of node.children ?? []) parent.set(child, node.id);
  const phaseOf = (id: number): string => {
    for (const generic of [false, true]) {
      for (let at: number | undefined = id; at !== undefined; at = parent.get(at)) {
        const name = clean(byId.get(at)!.callFrame.functionName);
        const hit = PHASES.find(([, pattern, g]) => g === generic && pattern.test(name));
        if (hit) return hit[0];
      }
    }
    return "JS, glue and profiler";
  };
  const originOf = (id: number): string => {
    for (let at: number | undefined = id; at !== undefined; at = parent.get(at)) {
      const name = clean(byId.get(at)!.callFrame.functionName);
      const hit = ORIGINS.find(([, pattern]) => pattern.test(name));
      if (hit) return hit[0];
    }
    return "other";
  };
  profile.samples.forEach((id, i) => {
    const frame = byId.get(id)!.callFrame;
    const name = clean(frame.functionName) || `(${frame.url.split("/").pop() || "anonymous"})`;
    const t = profile.timeDeltas[i] / 1000;
    self.set(name, (self.get(name) ?? 0) + t);
    const phase = phaseOf(id);
    phases.set(phase, (phases.get(phase) ?? 0) + t);
    const origin = originOf(id);
    origins.set(origin, (origins.get(origin) ?? 0) + t);
  });
  return { self, phases, origins, total: [...self.values()].reduce((a, b) => a + b, 0) };
}

function print(title: string, { self, phases, origins, total }: ReturnType<typeof summarise>) {
  console.log(`\n${title}: by origin\n\n| origin | ms | share |\n| --- | ---: | ---: |`);
  for (const [name, t] of [...origins].sort((a, b) => b[1] - a[1])) {
    console.log(`| ${name} | ${ms(t)} | ${((100 * t) / total).toFixed(1)} % |`);
  }
  console.log(`\n${title}\n\n| phase | ms | share |\n| --- | ---: | ---: |`);
  for (const [name, t] of [...phases].sort((a, b) => b[1] - a[1])) {
    if (t / total >= 0.001) console.log(`| ${name} | ${ms(t)} | ${((100 * t) / total).toFixed(1)} % |`);
  }
  console.log(`\n| function | self ms | share |\n| --- | ---: | ---: |`);
  for (const [name, t] of [...self].sort((a, b) => b[1] - a[1]).slice(0, TOP)) {
    console.log(`| \`${name.slice(0, 110).replaceAll("|", "\\|")}\` | ${ms(t)} | ${((100 * t) / total).toFixed(1)} % |`);
  }
}

const pct = (sorted: number[], p: number) => sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * p))] ?? 0;
const files = readdirSync(dir).filter((f) => f.endsWith(".txt"))
  .filter((f) => !only || f.split("-")[1] === only)
  .sort((a, b) => Number(a.split("-")[1]) - Number(b.split("-")[1]) || a.localeCompare(b));

for (const file of files) {
  const [family, nodes, edges] = file.replace(".txt", "").split("-");
  const n = Number(nodes);
  const [edgeText, captionText] = readFileSync(join(dir, file), "utf8").split("captions\n");
  const flat = new Uint32Array(edgeText.trim().split(/\s+/).map(Number));
  const captions = new Float32Array(captionText.trim().split(/\s+/).map(Number));

  if (profiling) await session.post("Profiler.start");
  let clock = performance.now();
  const options = new Options();
  options.preset = preset;
  options.captions = captions;
  const run = new Layout(n, flat, options);
  const setup = performance.now() - clock;
  const setupProfile = await stopProfile();
  if (profiling) await session.post("Profiler.start");
  const energy = run.engine === "energy";
  const calls: number[] = [];
  const levels = new Map<number, number>();
  let chunk = 1;
  let stopped = -1;
  let finish = 0;
  clock = performance.now();
  for (;;) {
    if (performance.now() - clock > limit) {
      stopped = run.progress().fraction;
      const began = performance.now();
      run.finish();
      finish = performance.now() - began;
      break;
    }
    const level = run.progress().level;
    const began = performance.now();
    const done = run.step(chunk);
    const took = performance.now() - began;
    calls.push(took);
    levels.set(level, (levels.get(level) ?? 0) + took);
    if (done) break;
    if (energy) chunk = took > SLICE_MS ? 1 : took < SLICE_MS / 4 ? Math.min(chunk * 2, ENERGY_MOVES) : chunk;
  }
  const stepping = performance.now() - clock;
  clock = performance.now();
  const result = run.result();
  const resultTime = performance.now() - clock;
  const stepProfile = await stopProfile();
  run.free();
  options.free();
  const sorted = calls.toSorted((a, b) => a - b);

  console.log(`\n## ${preset} · ${family} · ${nodes} nodes / ${edges} edges\n`);
  console.log(`setup ${ms(setup)} ms · stepping ${ms(stepping)} ms in ${calls.length} calls${stopped >= 0 ? ` (stopped at ${(100 * stopped).toFixed(1)} % of the plan, then finish() ${ms(finish)} ms)` : ""} · result ${ms(resultTime)} ms`);
  console.log(`step calls: median ${ms(pct(sorted, 0.5))} ms · p95 ${ms(pct(sorted, 0.95))} ms · longest ${ms(sorted.at(-1)!)} ms`);
  console.log(`crossings ${result.crossings} · overlaps ${result.clash}`);
  result.free();
  if (levels.size > 1) {
    console.log(`per level (coarsest is 0): ${[...levels].sort((a, b) => a[0] - b[0]).map(([l, t]) => `${l}: ${ms(t)} ms`).join(" · ")}`);
  }
  print("### Setup", summarise(setupProfile));
  print("### Stepping and result", summarise(stepProfile));
}
session.disconnect();
