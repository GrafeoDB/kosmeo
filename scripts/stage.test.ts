// node --test scripts/stage.test.ts   (after build-wasm: the offered layouts run on the built package)
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
// @ts-ignore: the site's stage is plain JavaScript in docs/, with no types of its own
import { count, engineLoader, SEEDED, fit, lerp, optionsFor, FORCE, OFFER } from "../docs/assets/stage.js";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");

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

test("Again is offered exactly where the seed changes the layout", async () => {
  const k = await import(pathToFileURL(join(ROOT, "crates", "bindings", "wasm", "pkg", "index.js")).href);
  await k.default();
  for (const [graph, presets] of Object.entries(OFFER as Record<string, string[]>)) {
    const g = JSON.parse(readFileSync(join(ROOT, "docs", "assets", "graphs", `${graph}.json`), "utf8"));
    for (const preset of presets) {
      const runs: string[] = [];
      for (const seed of [1, 2]) {
        const o = optionsFor(new k.Options(), g, preset, seed, { w: 1100, h: 416 });
        const r = await k.runLayout(g.nodeType.length, new Uint32Array(g.edges), o, { frames: false });
        runs.push(Array.from(r.positions).join(","));
        r.free(); o.free();
      }
      assert.equal(runs[0] !== runs[1], SEEDED.has(preset), `${preset} on ${graph}`);
    }
  }
});

test("lerp returns its ends at 0 and 1", () => {
  const a = new Float32Array([0, 10]), b = new Float32Array([4, 2]), out = new Float32Array(2);
  assert.deepEqual(Array.from(lerp(a, b, 0, out)), [0, 10]);
  assert.deepEqual(Array.from(lerp(a, b, 1, out)), [4, 2]);
  assert.deepEqual(Array.from(lerp(a, b, 0.5, out)), [2, 6]);
});

test("the stage's tree fills its wide frame", async () => {
  const k = await import(pathToFileURL(join(ROOT, "crates", "bindings", "wasm", "pkg", "index.js")).href);
  await k.default();
  const g = JSON.parse(readFileSync(join(ROOT, "docs", "assets", "graphs", "folders.json"), "utf8"));
  const o = new k.Options();
  optionsFor(o, g, "tree", 1, { w: 1100, h: 416 });
  const r = await k.runLayout(g.nodeType.length, new Uint32Array(g.edges), o, { frames: false });
  const p = r.positions;
  let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity;
  for (let i = 0; i < p.length; i += 2) { x0 = Math.min(x0, p[i]); x1 = Math.max(x1, p[i]); y0 = Math.min(y0, p[i + 1]); y1 = Math.max(y1, p[i + 1]); }
  r.free(); o.free();
  // a one-row tree of this graph is 12 times wider than tall; the frame is about 2.6
  assert.ok((x1 - x0) / (y1 - y0) < 5, `aspect ${((x1 - x0) / (y1 - y0)).toFixed(1)}`);
});

test("every layout the stage offers runs on its graph without an error", async () => {
  const k = await import(pathToFileURL(join(ROOT, "crates", "bindings", "wasm", "pkg", "index.js")).href);
  await k.default();
  for (const [graph, presets] of Object.entries(OFFER as Record<string, string[]>)) {
    const g = JSON.parse(readFileSync(join(ROOT, "docs", "assets", "graphs", `${graph}.json`), "utf8"));
    for (const preset of presets) {
      const o = new k.Options();
      optionsFor(o, g, preset, 1, { w: 1100, h: 416 });
      let frames = 0;
      const r = await k.runLayout(g.nodeType.length, new Uint32Array(g.edges), o, {
        frames: FORCE.has(preset),
        onFrame: (f: { positions: Float32Array }) => {
          frames++;
          assert.equal(f.positions.length, g.nodeType.length * 2);
          assert.ok(f.positions.every(Number.isFinite), `${preset} on ${graph}: a frame holds a non-finite coordinate`);
        },
      });
      assert.equal(r.positions.length, g.nodeType.length * 2, `${preset} on ${graph}`);
      assert.ok(Array.from(r.positions).every(Number.isFinite), `${preset} on ${graph}: a non-finite coordinate`);
      // the stage draws frames for the force presets: the frame path must run there, and not for the placed ones
      if (FORCE.has(preset)) assert.ok(frames > 0, `${preset} on ${graph} sent no frame`);
      else assert.equal(frames, 0, `${preset} on ${graph} sent frames`);
      r.free(); o.free();
    }
  }
});
