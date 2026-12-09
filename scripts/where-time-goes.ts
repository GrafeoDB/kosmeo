// Where a layout's time goes in WASM (the 0.4.0 breakdown behind docs/performance.md): per ladder graph, the time to
// build, to step to done and to get the result; the time per force level; the step calls as the runner makes them
// (their median, 95th percentile and longest, which is what a frame waits on); and the CPU profile's self time per
// Rust function. No engine code changes: the profile comes from V8's sampler over the shipped build.
//   cargo run --release -p kosmeo-test-graphs --example ladder -- --write DIR
//   ./scripts/build-wasm.sh && node scripts/where-time-goes.ts DIR [preset] [nodes]
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { Session } from "node:inspector/promises";
import init, { Layout, Options } from "../crates/bindings/wasm/pkg/kosmeo.js";

// The runner's chunking (crates/bindings/wasm/runner.ts): energy chunks double up to 16 moves while under a quarter
// of the slice, force chunks are step(1)
const ENERGY_MOVES = 16;
const SLICE_MS = 8;
const TOP = 15;

type Node = { id: number; callFrame: { functionName: string; url: string }; hitCount: number; children?: number[] };
type Profile = { nodes: Node[]; startTime: number; endTime: number; samples: number[]; timeDeltas: number[] };

await init();
const [dir, preset = "kosmeo", only]: string[] = process.argv.slice(2);
const session = new Session();
session.connect();
await session.post("Profiler.enable");
await session.post("Profiler.setSamplingInterval", { interval: 100 });

const pct = (sorted: number[], p: number) => sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * p))];
const files = readdirSync(dir).filter((f) => f.endsWith(".txt"))
  .filter((f) => !only || f.split("-")[1] === only)
  .sort((a, b) => Number(a.split("-")[1]) - Number(b.split("-")[1]) || a.localeCompare(b));

for (const file of files) {
  const [family, nodes, edges] = file.replace(".txt", "").split("-");
  const n = Number(nodes);
  const [edgeText, captionText] = readFileSync(join(dir, file), "utf8").split("captions\n");
  const flat = new Uint32Array(edgeText.trim().split(/\s+/).map(Number));
  const captions = new Float32Array(captionText.trim().split(/\s+/).map(Number));

  await session.post("Profiler.start");
  let clock = performance.now();
  const options = new Options();
  options.preset = preset;
  options.captions = captions;
  const run = new Layout(n, flat, options);
  const setup = performance.now() - clock;
  const energy = run.engine === "energy";
  const calls: number[] = [];
  const levels = new Map<number, number>();
  let chunk = 1;
  clock = performance.now();
  for (;;) {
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
  const { profile } = (await session.post("Profiler.stop")) as unknown as { profile: Profile };
  run.free();
  options.free();

  // Self time per function: each sample's delta goes to the node it landed in
  const self = new Map<string, number>();
  const byId = new Map(profile.nodes.map((node) => [node.id, node]));
  profile.samples.forEach((id, i) => {
    const frame = byId.get(id)!.callFrame;
    const name = frame.functionName || `(${frame.url.split("/").pop() || "anonymous"})`;
    self.set(name, (self.get(name) ?? 0) + profile.timeDeltas[i] / 1000);
  });
  const total = [...self.values()].reduce((a, b) => a + b, 0);
  const sorted = calls.toSorted((a, b) => a - b);
  const ms = (v: number) => v.toFixed(v < 10 ? 2 : 0);

  console.log(`\n## ${preset} · ${family} · ${nodes} nodes / ${edges} edges\n`);
  console.log(`setup ${ms(setup)} ms · stepping ${ms(stepping)} ms in ${calls.length} calls · result ${ms(resultTime)} ms`);
  console.log(`step calls: median ${ms(pct(sorted, 0.5))} ms · p95 ${ms(pct(sorted, 0.95))} ms · longest ${ms(sorted.at(-1)!)} ms`);
  console.log(`crossings ${result.crossings} · overlaps ${result.clash}`);
  if (levels.size > 1) {
    console.log(`per level (coarsest is 0): ${[...levels].sort((a, b) => a[0] - b[0]).map(([l, t]) => `${l}: ${ms(t)} ms`).join(" · ")}`);
  }
  console.log(`\n| function | self ms | share |\n| --- | ---: | ---: |`);
  for (const [name, t] of [...self].sort((a, b) => b[1] - a[1]).slice(0, TOP)) {
    console.log(`| \`${name.replaceAll("|", "\\|")}\` | ${ms(t)} | ${((100 * t) / total).toFixed(1)} % |`);
  }
}
session.disconnect();
