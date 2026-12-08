// Checks the built WASM package (crates/bindings/wasm/pkg) on the real engine: a 30-node grid laid out to the end
// with kosmeo gives finite positions that moved, long captions and big nodes make the layout wider, and the finished
// result is projected: no node boxes overlap, and the goals it missed come back as a list. Then every engine entry
// (`kosmeo/energy`, `kosmeo/force`, `kosmeo/layered`) in each of its forms draws a preset of its own, refuses one of
// another engine with EngineNotEnabled naming the entry that draws it, and lists in presetNames() what `kosmeo/entries`
// says it draws. Run after ./scripts/build-wasm.sh: node scripts/check-wasm.ts
import { cpSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import init, { Layout, Options, presetNames } from "../crates/bindings/wasm/pkg/kosmeo.js";
import { entryOf } from "../crates/bindings/wasm/pkg/entries.js";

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
  options.preset = "kosmeo";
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

// The engine entries: what each draws, one preset of its own to draw, and the presets it must refuse
const pkg = new URL("../crates/bindings/wasm/pkg/", import.meta.url);
const every: string[] = presetNames().map((p: { name: string }) => p.name);
const ENTRIES: [string, string[], string][] = [["energy", ["energy", "force"], "kosmeo"], ["force", ["force"], "classic"], ["layered", ["layered"], "tree"]];
const kosmeoError = (build: () => unknown, code: string, text: string): boolean => {
  try {
    build();
    return false;
  } catch (e) {
    return e?.name === "KosmeoError" && e.code === code && String(e.message).includes(text);
  }
};
// The forms that fetch the module as a file, which Node can't: they are given its bytes
const fetches = (form: string) => form.startsWith("asset/") || form === "browser.js";
let forms = 0;
for (const [dir, engines, own] of ENTRIES) {
  const draws = every.filter((name) => engines.includes(entryOf(name)));
  const refused = every.filter((name) => !draws.includes(name));
  // wasm.js first: index.js loads it, which would leave its backend() already set
  for (const form of ["wasm.js", "asset/index.js", "index.js", "browser.js", "js/index.js"]) {
    const where = `kosmeo/${dir} (${form})`;
    const entry = await import(new URL(`${dir}/${form}`, pkg).href);
    const wasm = form !== "js/index.js";
    if (wasm && form !== "index.js" && entry.backend?.() !== null) failures.push(`${where}: backend() is ${entry.backend?.()} before init()`);
    await entry.default(fetches(form) ? { module_or_path: readFileSync(new URL(`${dir}/asset/kosmeo_bg.wasm`, pkg)) } : undefined);
    if (wasm && entry.backend?.() !== "wasm") failures.push(`${where}: backend() is ${entry.backend?.()} after init(), not "wasm"`);
    const names = entry.presetNames().map((p: { name: string }) => p.name);
    if (names.join() !== draws.join()) failures.push(`${where}: presetNames() is ${names.join()}, expected ${draws.join()}`);
    const options = new entry.Options();
    options.preset = own;
    const run = new entry.Layout(30, new Uint32Array(edges), options);
    let calls = 0;
    while (!run.step(1000) && calls < 10000) calls++;
    if (calls >= 10000) failures.push(`${where}: ${own} never finished`);
    if (!run.result().positions.every(Number.isFinite)) failures.push(`${where}: ${own} gave positions that are not finite`);
    for (const name of refused) {
      const other = new entry.Options();
      other.preset = name;
      const message = `kosmeo/${entryOf(name)}`;
      if (!kosmeoError(() => new entry.Layout(30, new Uint32Array(edges), other), "EngineNotEnabled", message))
        failures.push(`${where}: ${name} is not refused with EngineNotEnabled naming ${message}`);
      if (!kosmeoError(() => entry.presetDials(name), "EngineNotEnabled", `this is kosmeo/${dir}`))
        failures.push(`${where}: presetDials(${name}) is not refused with EngineNotEnabled`);
      if (!kosmeoError(() => entry.layoutName(name, 3), "EngineNotEnabled", name)) failures.push(`${where}: layoutName(${name}) is not refused`);
    }
    forms++;
  }
}
// The root's WASM forms say which build they are, as index.js does: null before init(), "wasm" after
for (const form of ["wasm.js", "asset/index.js", "index.js", "browser.js"]) {
  const entry = await import(new URL(form, pkg).href);
  if (form !== "index.js" && entry.backend?.() !== null) failures.push(`kosmeo (${form}): backend() is ${entry.backend?.()} before init()`);
  await entry.default(fetches(form) ? { module_or_path: readFileSync(new URL("asset/kosmeo_bg.wasm", pkg)) } : undefined);
  if (entry.backend?.() !== "wasm") failures.push(`kosmeo (${form}): backend() is ${entry.backend?.()} after init(), not "wasm"`);
}
// ... and after initSync() as after init(): each from a fresh copy of the package, so its glue is not yet initialised
// and instantiates the module from the bytes given
for (const form of ["wasm.js", "asset/index.js"]) {
  const copy = mkdtempSync(join(tmpdir(), "kosmeo-sync-"));
  cpSync(fileURLToPath(pkg), copy, { recursive: true });
  const entry = await import(pathToFileURL(join(copy, form)).href);
  if (entry.backend() !== null) failures.push(`kosmeo (${form}): a fresh copy's backend() is ${entry.backend()} before initSync()`);
  entry.initSync({ module: readFileSync(new URL("asset/kosmeo_bg.wasm", pkg)) });
  const options = new entry.Options();
  options.preset = "circle";
  const drawn = new entry.Layout(4, new Uint32Array([0, 1, 1, 2, 2, 3]), options);
  if (!drawn.positions().every(Number.isFinite)) failures.push(`kosmeo (${form}): no layout after initSync()`);
  rmSync(copy, { recursive: true, force: true });
  if (entry.backend() !== "wasm") failures.push(`kosmeo (${form}): backend() is ${entry.backend()} after initSync(), not "wasm"`);
}
// The "browser" condition's entry (browser.js, the asset form with the JS fallback) exports what index.js does
for (const dir of ["", "energy/", "force/", "layered/"]) {
  const names = async (form: string) => Object.keys(await import(new URL(`${dir}${form}`, pkg).href)).sort().join();
  const [main, browser] = [await names("index.js"), await names("browser.js")];
  if (main !== browser) failures.push(`kosmeo/${dir}browser.js exports ${browser}, index.js ${main}`);
}
if (failures.length) {
  console.error("FAIL:", failures.join("; "));
  process.exit(1);
}
console.log(`ok: 30 nodes laid out, width ${width(plain.last).toFixed(0)}, with long captions ${width(long.last).toFixed(0)}`);
console.log(`ok: ${forms} engine entry forms draw their own presets and refuse the others`);
