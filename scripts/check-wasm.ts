// Checks the built WASM package (crates/bindings/wasm/pkg) on the real engine: a 30-node grid laid out to the end
// with spectral gives finite positions that moved, long captions and big nodes make the layout wider, and the finished
// result is projected: no node boxes overlap, and the goals it missed come back as a list.
// Run after ./scripts/build-wasm.sh: node scripts/check-wasm.ts
import init, { Layout, Options } from "../crates/bindings/wasm/pkg/kosmeo.js";

await init();

const edges: number[] = [];
for (let y = 0; y < 6; y++) {
  for (let x = 0; x < 5; x++) {
    const v = y * 5 + x;
    if (x < 4) edges.push(v, v + 1);
    if (y < 5) edges.push(v, v + 5);
  }
}

function run(captions: Float32Array | undefined, size: Float32Array | undefined) {
  const options = new Options();
  options.preset = "spectral";
  options.compactness = 0.3;
  options.captions = captions;
  options.size = size;
  options.resultBudget = 4000000;
  const layout = new Layout(30, new Uint32Array(edges), options);
  const first = layout.positions();
  while (!layout.step(1000)) {}
  return { first, last: layout.positions(), result: layout.result() };
}

const width = (p: ArrayLike<number>): number => {
  let lo = Infinity, hi = -Infinity;
  for (let i = 0; i < p.length; i += 2) { lo = Math.min(lo, p[i]); hi = Math.max(hi, p[i]); }
  return hi - lo;
};

const plain = run(undefined);
const long = run(new Float32Array(Array.from({ length: 30 }, () => [120, 12]).flat()));
const big = run(undefined, new Float32Array(30).fill(30));
const failures: string[] = [];
if (!plain.last.every(Number.isFinite)) failures.push("positions are not all finite");
if (plain.last.every((x, i) => x === plain.first[i])) failures.push("positions never moved");
if (!(width(long.last) > width(plain.last))) failures.push(`long captions are not wider: ${width(long.last)} against ${width(plain.last)}`);
if (!(width(big.result.positions) > width(plain.result.positions))) failures.push(`big nodes are not spread wider: ${width(big.result.positions)} against ${width(plain.result.positions)}`);
for (const [name, run] of [["plain", plain], ["long captions", long]]) {
  if (run.result.positions.length !== 60) failures.push(`${name}: result has ${run.result.positions.length} values`);
  if (run.result.clash !== 0) failures.push(`${name}: ${run.result.clash} node boxes overlap after projection`);
  if (!Array.isArray(run.result.missed)) failures.push(`${name}: missed is not a list`);
}
// The force engine with a fixed step count and the fast motion, as grafeo-ui's sync mode runs it
const fixed = new Options();
fixed.preset = "classic";
fixed.motion = "fast";
fixed.maxIterations = 50;
const counted = new Layout(30, new Uint32Array(edges), fixed);
let steps = 0;
while (!counted.step(30) && steps < 10000) steps++;
if (steps >= 10000) failures.push("classic with maxIterations 50 never finished");
if (!counted.result().positions.every(Number.isFinite)) failures.push("classic gave positions that are not finite");
if (failures.length) {
  console.error("FAIL:", failures.join("; "));
  process.exit(1);
}
console.log(`ok: 30 nodes laid out, width ${width(plain.last).toFixed(0)}, with long captions ${width(long.last).toFixed(0)}`);
