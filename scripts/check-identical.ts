// Checks that WASM gives byte-identical layouts to native (design section 11): every case written by
//   cargo run --release -p kosmeo-test-graphs --example identical -- DIR
// is laid out again through the WASM package, and the FNV-1a 64 hash of its result positions (each f32 as its
// little-endian bytes) must equal the native one, whatever chunks the run is stepped in: native steps by 1000, and each
// case here by the next of CHUNKS. Warm cases carry `previous` (f32 bits in hex) and `pinned` sections,
// and `key=value` options on their index line (JSON objects and comma lists included, for `hide`, `types` and the
// type arrays); a `drag=node,x,y` extra is a drag made after create, before the first step, in index-line order.
// Run: node scripts/check-identical.ts DIR [ENTRY], ENTRY the build
// to check (the WASM build `crates/bindings/wasm/pkg/kosmeo.js` unless given; `.../pkg/js/index.js` for the
// plain-JavaScript build, `.../pkg/asset/index.js` for the entry with the module as a file, `.../pkg/energy/kosmeo.js`
// for an engine entry, which runs only the cases of the presets it draws). The cases run in one
// child process per core; with `KOSMEO_SHARD=k/n` set, this process runs only cases k, k + n, k + 2n and so on.
// `KOSMEO_PART=k/n` (k from 1) checks only part k of n of the cases, so CI can split one entry over n jobs.
import { spawn } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { availableParallelism } from "node:os";
import { dirname, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [dir, entry = "crates/bindings/wasm/pkg/kosmeo.js"]: [string, string] = process.argv.slice(2);
const [part, parts] = (process.env.KOSMEO_PART ?? "1/1").split("/").map(Number);
if (!(Number.isInteger(part) && Number.isInteger(parts) && part >= 1 && part <= parts)) {
  console.error(`KOSMEO_PART must be k/n with 1 <= k <= n, not ${process.env.KOSMEO_PART}`);
  process.exit(2);
}
// Each case keeps its number in the whole list, which picks its chunk size
const numbered = readFileSync(join(dir, "expected.txt"), "utf8").trim().split("\n")
  .map((line, i) => ({ line, i })).filter(({ i }) => i % parts === part - 1);
const cases = numbered.map(({ line }) => line);
const verdict = (l: string) => l.startsWith("same") || l.startsWith("DIFFERENT") || l.startsWith("skipped");
if (!process.env.KOSMEO_SHARD) {
  const shards = Math.min(availableParallelism(), cases.length);
  const results = await Promise.all(Array.from({ length: shards }, (_, k) => new Promise<[number, string[]]>((done) => {
    const child = spawn(process.execPath, process.argv.slice(1), { env: { ...process.env, KOSMEO_SHARD: `${k}/${shards}` } });
    let out = "";
    child.stdout.on("data", (chunk) => (out += chunk));
    child.stderr.on("data", (chunk) => (out += chunk));
    child.on("close", (code) => done([code ?? 1, out.trim().split("\n")]));
  })));
  // Back in case order: shard k printed cases k, k + n, ...
  for (let i = 0; i < cases.length; i++)
    console.log(results[i % shards][1].filter(verdict)[Math.floor(i / shards)] ?? `MISSING  ${cases[i].split(" ")[0]}`);
  const failed = results.filter(([code]) => code !== 0);
  for (const [, out] of failed) console.error(out.filter((l) => !verdict(l)).join("\n"));
  if (failed.length) {
    console.error(`FAIL: ${failed.length} shard(s) failed between native and ${entry}`);
    process.exit(1);
  }
  const skipped = results.flatMap(([, out]) => out).filter((l) => l.startsWith("skipped")).length;
  console.log(`ok: native and ${entry} give the same bytes on ${cases.length} cases${parts > 1 ? ` (part ${part} of ${parts})` : ""}${skipped ? `, ${skipped} cases of other engines skipped` : ""}`);
  process.exit(0);
}
const [shard, shards] = process.env.KOSMEO_SHARD.split("/").map(Number);
const kosmeo = await import(pathToFileURL(resolve(entry)).href);
// kosmeo/asset fetches the .wasm beside it, which Node's fetch can't do from a file: URL: hand it a Response served
// as application/wasm, so the result comes through WebAssembly.instantiateStreaming
const wasmFile = join(dirname(resolve(entry)), "kosmeo_bg.wasm");
const served = existsSync(wasmFile) && new Response(readFileSync(wasmFile), { headers: { "content-type": "application/wasm" } });
await kosmeo.default(served ? { module_or_path: served } : undefined);
// Read after init(): the main entry binds its classes then
const { Layout, Options } = kosmeo;
// An engine entry runs the cases of the presets it draws, by their 2D or 3D name
const drawn = new Set(kosmeo.presetNames().flatMap((p: { name: string; name3d: string | null }) => [p.name, p.name3d]));
const fnv1a = (bytes: Uint8Array): string => {
  let hash = 0xcbf29ce484222325n;
  for (const byte of bytes) hash = BigInt.asUintN(64, (hash ^ BigInt(byte)) * 0x100000001b3n);
  return hash.toString(16).padStart(16, "0");
};
// Chunk sizes taken in turn by case, so the check also holds a run to the same bytes however it is stepped
const CHUNKS = [1000, 512, 4096, 7, 0xffffffff];
const failures: string[] = [];
for (const [index, line] of cases.entries()) {
  if (index % shards !== shard) continue;
  const chunk = CHUNKS[numbered[index].i % CHUNKS.length];
  const [file, preset, nodes, expected, ...extras] = line.split(" ");
  if (!drawn.has(preset)) {
    console.log(`skipped  ${file}  ${preset} is drawn by another entry`);
    continue;
  }
  const [edgeText, rest] = readFileSync(join(dir, file), "utf8").split("captions\n");
  const [captionText, warmText = ""] = rest.split("previous\n");
  const [previousText = "", pinnedText = ""] = warmText.split("pinned\n");
  const options = new Options();
  options.preset = preset;
  options.captions = new Float32Array(captionText.trim().split(/\s+/).map(Number));
  if (previousText.trim()) {
    const bits = previousText.trim().split(/\s+/).map((hex) => parseInt(hex, 16));
    options.previous = new Float32Array(new Uint32Array(bits).buffer);
  }
  if (pinnedText.trim()) options.pinned = new Uint8Array(pinnedText.trim().split(/\s+/).map(Number));
  // `key=value` options: a JSON object (`hide={"node":"B"}`), a comma list (numbers as a typed array, else names),
  // a number, or a string
  const drags: number[][] = [];
  for (const extra of extras) {
    const at = extra.indexOf("=");
    const [key, value] = [extra.slice(0, at), extra.slice(at + 1)];
    if (key === "drag") {
      drags.push(value.split(",").map(Number));
      continue;
    }
    const list = value.split(",");
    if (value.startsWith("{")) options[key] = JSON.parse(value);
    else if (list.length > 1)
      // `nodeType`, `edgeType` and `group` as a Uint32Array, other numbers (such as `size`) as a Float32Array, else names
      options[key] = !list.every((x) => x !== "" && !Number.isNaN(Number(x)))
        ? list
        : ["nodeType", "edgeType", "group"].includes(key)
          ? new Uint32Array(list.map(Number))
          : new Float32Array(list.map(Number));
    else if (value === "true" || value === "false") options[key] = value === "true";
    else options[key] = Number.isNaN(Number(value)) ? value : Number(value);
  }
  const run = new Layout(Number(nodes), new Uint32Array(edgeText.trim().split(/\s+/).map(Number)), options);
  for (const [node, x, y] of drags) run.drag(node, x, y);
  let done = false;
  for (let calls = 0; calls < 10_000_000 && !done; calls++) done = run.step(chunk);
  if (!done) throw new Error(`${file} never finished`);
  const positions = run.result().positions;
  const got = fnv1a(new Uint8Array(new Float32Array(positions).buffer));
  console.log(`${got === expected ? "same" : "DIFFERENT"}  ${file}  native ${expected}  ${entry} ${got} by step(${chunk})`);
  if (got !== expected) failures.push(file);
}
if (failures.length) {
  console.error(`FAIL: ${failures.length} case(s) differ between native and ${entry}`);
  process.exit(1);
}
console.log(`ok: native and ${entry} give the same bytes`);
