// node --test scripts/stage.test.ts   (after build-wasm: the offered layouts run on the built package)
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
// @ts-ignore: the site's stage is plain JavaScript in docs/, with no types of its own
import { behind, busyLine, wheelZoom, count, engineLoader, fit, lerp, DATASETS, PRESETS, DIMS, FORCE, SLOW, dimAfter, dimsFor, formName, mainNodeOf, offReason, optionsFor, seeded } from "../docs/assets/stage.js";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");

const built = async () => {
  const k = await import(pathToFileURL(join(ROOT, "crates", "bindings", "wasm", "pkg", "index.js")).href);
  await k.default();
  return k;
};
const graphOf = (file: string) => JSON.parse(readFileSync(join(ROOT, "docs", "assets", "graphs", `${file}.json`), "utf8"));
const combos = () => DATASETS.flatMap((d: any) => PRESETS.flatMap((preset: string) => dimsFor(preset).map((dim: string) => ({ d, preset, dim }))))
  .filter(({ d, preset, dim }: any) => !SLOW.has(`${d.id}/${preset}/${dim}`));

test("fit keeps the aspect and stays inside the padding", () => {
  // kosmeo's y points up and the canvas's down: the point with the larger y is drawn higher
  const out = fit(new Float32Array([0, 0, 10, 5]), 2, 200, 200, 10);
  assert.deepEqual(Array.from(out), [10, 145, 190, 55]);
  const flat = fit(new Float32Array([0, 0, 0, 1, 2, 0, 3, 3, 9]), 3, 100, 50, 5);
  for (let i = 0; i < flat.length; i += 2) {
    assert.ok(flat[i] >= 5 && flat[i] <= 95 && flat[i + 1] >= 5 && flat[i + 1] <= 45);
  }
});

test("counts read as English", () => {
  assert.equal(count(0, "overlap"), "0 overlaps");
  assert.equal(count(1, "overlap"), "1 overlap");
  assert.equal(count(149946, "crossing"), "149,946 crossings");
});

test("a second call while the engine loads waits for its init", async () => {
  let ready = false, imports = 0;
  const slowModule = { default: () => new Promise<void>((r) => setTimeout(() => { ready = true; r(); }, 30)) };
  const engine = engineLoader("base", async () => { imports++; return slowModule; });
  const first = engine(), second = engine();
  const got = await second;
  assert.ok(ready, "the second caller got the engine before its init finished");
  assert.equal(got.k, slowModule);
  assert.equal(got.js, false);
  assert.equal(imports, 1);
  await first;
});

test("a refused WebAssembly build falls back to the JavaScript one", async () => {
  const js = { default: async () => {} };
  const engine = engineLoader("base", async (url: string) => {
    if (url.includes("/asset/")) return { default: async () => { throw new Error("refused"); } };
    return js;
  });
  const got = await engine();
  assert.equal(got.k, js);
  assert.equal(got.js, true);
});

test("lerp returns its ends at 0 and 1", () => {
  const a = new Float32Array([0, 10]), b = new Float32Array([4, 2]), out = new Float32Array(2);
  assert.deepEqual(Array.from(lerp(a, b, 0, out)), [0, 10]);
  assert.deepEqual(Array.from(lerp(a, b, 1, out)), [4, 2]);
  assert.deepEqual(Array.from(lerp(a, b, 0.5, out)), [2, 6]);
});

test("datasets match their files", () => {
  for (const d of DATASETS) {
    const g = JSON.parse(readFileSync(join(ROOT, "docs", "assets", "graphs", `${d.file}.json`), "utf8"));
    assert.equal(g.nodeType.length, d.nodes, d.id);
  }
  assert.deepEqual(DATASETS.map((d: { label: string }) => d.label), ["Small", "Medium", "Large"]);
});

test("3D names", () => {
  assert.deepEqual(PRESETS.map((p: string) => formName(p, "3D")), ["kosmeo", "classic", "multilevel", "onion", "orbit", "islands"]);
  assert.deepEqual(PRESETS.map((p: string) => formName(p, "2.5D")), PRESETS);
});

test("main node: the root, else the highest degree", () => {
  assert.equal(mainNodeOf({ root: 7, nodeType: [0], edges: [0, 1] }), 7);
  assert.equal(mainNodeOf({ root: null, nodeType: [0, 0, 0, 0], edges: [0, 1, 1, 2, 1, 3, 2, 3] }), 1);
  assert.equal(mainNodeOf({ root: null, nodeType: [0, 0], edges: [0, 1] }), 0);
});

test("grey-out reasons", () => {
  const s = { dataset: "large", preset: "kosmeo", dim: "2D" };
  // kosmeo's coarse path draws Large in 3D in about 3 s, so nothing is too slow for the stage any more
  assert.equal(offReason("dim", "3D", s), null);
  assert.equal(offReason("dim", "2.5D", s), null);
  assert.equal(offReason("dim", "3D", { ...s, dataset: "small" }), null);
});

test("a pick listed as too slow is greyed, and a pick landing on it falls back to 2D", () => {
  SLOW.add("large/kosmeo/3D");
  try {
    assert.match(offReason("dim", "3D", { dataset: "large", preset: "kosmeo", dim: "2D" }) ?? "", /too long/);
    assert.equal(offReason("dim", "3D", { dataset: "small", preset: "kosmeo", dim: "2D" }), null);
    assert.equal(dimAfter({ dataset: "large", preset: "kosmeo", dim: "3D" }), "2D");
  } finally {
    SLOW.delete("large/kosmeo/3D");
  }
});

test("2.5D is offered only on kosmeo, classic and multilevel", () => {
  for (const preset of ["kosmeo", "classic", "multilevel"]) assert.deepEqual(dimsFor(preset), DIMS, preset);
  for (const preset of ["radial", "focus", "grouped"]) assert.deepEqual(dimsFor(preset), ["2D", "3D"], preset);
});

test("a pick that leaves the dimension unavailable falls back to 2D", () => {
  assert.equal(dimAfter({ dataset: "small", preset: "radial", dim: "2.5D" }), "2D");
  assert.equal(dimAfter({ dataset: "small", preset: "classic", dim: "2.5D" }), "2.5D");
  assert.equal(dimAfter({ dataset: "large", preset: "kosmeo", dim: "3D" }), "3D");
  assert.equal(dimAfter({ dataset: "small", preset: "radial", dim: "3D" }), "3D");
});

test("2.5D hides each dataset's own pick", () => {
  assert.deepEqual(DATASETS.map((d: any) => optionsFor({}, graphOf(d.file), "classic", "2.5D", 1).hide), [{ node: "City" }, { node: "City" }, { node: "Disease" }]);
  assert.equal(optionsFor({}, graphOf("sample"), "classic", "2D", 1).hide, undefined);
  // Steven: Medium hides City and Place; the engine takes one node type until 0.4.0's several-types work
  assert.deepEqual(DATASETS.map((d: any) => d.hide), [["City"], ["City", "Place"], ["Disease"]]);
});

// Each combination's seed-1 positions from the sweep, which the seed test compares against
const first = new Map<string, string>();

test("every combination runs, with frames exactly for the force presets", async () => {
  const k = await built();
  for (const { d, preset, dim } of combos()) {
    const g = graphOf(d.file), at = `${preset} ${dim} on ${d.id}`;
    const o = optionsFor(new k.Options(), g, preset, dim, 1);
    let frames = 0;
    const r = await k.runLayout(g.nodeType.length, new Uint32Array(g.edges), o, {
      frames: FORCE.has(preset),
      onFrame: (f: { positions: Float32Array }) => { frames++; assert.ok(f.positions.every(Number.isFinite), `${at}: a frame`); },
    });
    assert.equal(r.positions.length, g.nodeType.length * (dim === "3D" ? 3 : 2), at);
    assert.ok(Array.from(r.positions).every(Number.isFinite), `${at}: a non-finite coordinate`);
    assert.equal(frames > 0, FORCE.has(preset), `${at}: frames`);
    if (dim === "2.5D") assert.equal(r.hidden?.type, d.hide[0], `${at}: the type hidden`);
    first.set(at, Array.from(r.positions).join(","));
    r.free(); o.free();
  }
});

test("Again exactly where the seed changes the layout", async () => {
  const k = await built();
  for (const { d, preset, dim } of combos()) {
    // Seed 1 is the run above; only seed 2 runs here
    const g = graphOf(d.file), runs: string[] = [first.get(`${preset} ${dim} on ${d.id}`)!];
    for (const seed of [2]) {
      const o = optionsFor(new k.Options(), g, preset, dim, seed);
      const r = await k.runLayout(g.nodeType.length, new Uint32Array(g.edges), o, { frames: false });
      runs.push(Array.from(r.positions).join(","));
      r.free(); o.free();
    }
    assert.equal(runs[0] !== runs[1], seeded(preset, d.id, dim), `${preset} ${dim} on ${d.id}`);
  }
});

test("grouped is capped below 1,000 nodes in 2D and 2.5D only", () => {
  const medium = graphOf("pied-piper"), large = graphOf("reactome");
  assert.equal(optionsFor({}, medium, "grouped", "2.5D", 1).budget, 60000);
  assert.equal(optionsFor({}, medium, "grouped", "2D", 1).budget, 60000);
  // a numeric budget is refused in 3D and by the built grouped from 1,000 nodes
  assert.equal(optionsFor({}, medium, "grouped", "3D", 1).budget, undefined);
  assert.equal(optionsFor({}, large, "grouped", "2.5D", 1).budget, undefined);
});

test("kosmeo is capped up to 300 nodes (Small and Medium); Large takes the coarse path uncapped", () => {
  const small = graphOf("sample"), medium = graphOf("pied-piper"), large = graphOf("reactome");
  assert.equal(optionsFor({}, small, "kosmeo", "2D", 1).budget, 8800);
  assert.equal(optionsFor({}, medium, "kosmeo", "2D", 1).budget, 8800);
  // a cap on the coarse path starves classic's refinement: 400,000 left 8,816 overlaps where none is 0
  assert.equal(optionsFor({}, large, "kosmeo", "2D", 1).budget, undefined);
  assert.equal(optionsFor({}, large, "kosmeo", "2.5D", 1).budget, undefined);
  assert.equal(optionsFor({}, large, "kosmeo", "3D", 1).budget, undefined);
  assert.equal(offReason("dim", "3D", { dataset: "large", preset: "kosmeo", dim: "2D", nothingToHide: new Set() }), null);
  assert.equal(offReason("dim", "3D", { dataset: "large", preset: "classic", dim: "2D", nothingToHide: new Set() }), null);
});

test("only a dimension greys; a dataset or preset pick falls back to 2D instead", () => {
  const s = { dataset: "small", preset: "kosmeo", dim: "3D" };
  assert.equal(offReason("dataset", "large", s), null);
  assert.equal(offReason("preset", "kosmeo", { ...s, dataset: "large", preset: "classic" }), null);
});

test("2.5D's hidden layer sits behind, shifted, and the front stays put", () => {
  const xy = new Float32Array([10, 10, 50, 50, 90, 90]), opacity = new Float32Array([1, 0.25, 1]);
  assert.deepEqual(Array.from(behind(xy, opacity, 6, 8)), [10, 10, 56, 58, 90, 90]);
  assert.deepEqual(Array.from(xy), [10, 10, 50, 50, 90, 90]);
  assert.equal(behind(xy, null, 6, 8), xy);
});

test("classic from 1,000 nodes in 2D ignores the seed", () => {
  assert.equal(seeded("classic", "large", "2D"), false);
  // the underlay places the hidden nodes from the seed
  assert.equal(seeded("classic", "large", "2.5D"), true);
  assert.equal(seeded("classic", "large", "3D"), true);
  assert.equal(seeded("classic", "medium", "2D"), true);
});

test("the wheel zooms only an engaged canvas, by how far it turned, and lets the page scroll at a limit", () => {
  const v = { yaw: 0, pitch: 0, zoom: 1 };
  assert.equal(wheelZoom(v, 100, false), null);
  const small = wheelZoom(v, 4, true)!, big = wheelZoom(v, 100, true)!;
  assert.ok(small.zoom < 1 && small.zoom > 0.98, `${small.zoom}`);
  assert.ok(big.zoom < small.zoom);
  assert.ok(wheelZoom(v, -100, true)!.zoom > 1);
  assert.equal(wheelZoom({ ...v, zoom: 0.5 }, 100, true), null);
  assert.equal(wheelZoom({ ...v, zoom: 4 }, -100, true), null);
});

test("a long run says how far it is", () => {
  assert.equal(busyLine(undefined), "Laying out…");
  assert.equal(busyLine(0.424), "Laying out… 42%");
});
