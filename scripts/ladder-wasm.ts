// The shared ladder's graphs (the test-graphs note) in WASM: per graph, the time to build the layout, to step it to
// done and to get its result, with the graphs written by the native run:
//   cargo run --release -p kosmeo-test-graphs --example ladder -- --write DIR
//   ./scripts/build-wasm.sh && node scripts/ladder-wasm.ts DIR [preset]
// The preset defaults to kosmeo, as in the native run. WASM has no stepsPerNode, so the step budget differs from
// the native run's and so can the times and measures.
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import init, { Layout, Options } from "../crates/bindings/wasm/pkg/kosmeo.js";

await init();
const [dir, preset = "kosmeo"]: [string, string] = process.argv.slice(2);
const files: string[] = readdirSync(dir).filter((f) => f.endsWith(".txt"))
  .sort((a, b) => Number(a.split("-")[1]) - Number(b.split("-")[1]) || a.localeCompare(b));
console.log("| preset | family | nodes / edges | setup s | to done s | result s | crossings | overlaps |");
console.log("| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |");
for (const file of files) {
  const [family, nodes, edges] = file.replace(".txt", "").split("-");
  const n = Number(nodes);
  const [edgeText, captionText] = readFileSync(join(dir, file), "utf8").split("captions\n");
  const flat = new Uint32Array(edgeText.trim().split(/\s+/).map(Number));
  const captions = new Float32Array(captionText.trim().split(/\s+/).map(Number));
  let clock = performance.now();
  const options = new Options();
  options.preset = preset;
  options.captions = captions;
  const run = new Layout(n, flat, options);
  const setup = (performance.now() - clock) / 1000;
  clock = performance.now();
  while (!run.step(n)) {}
  const toDone = (performance.now() - clock) / 1000;
  clock = performance.now();
  const result = run.result();
  const resultTime = (performance.now() - clock) / 1000;
  run.free();
  options.free();
  console.log(`| ${preset} | ${family} | ${nodes} / ${edges} | ${setup.toFixed(2)} | ${toDone.toFixed(2)} | ${resultTime.toFixed(2)} | ${result.crossings} | ${result.clash} |`);
}
