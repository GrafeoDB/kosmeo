// node --test scripts/gallery.test.mjs   (after build-wasm: the gallery draws with the built package)
import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { gzipSync } from "node:zlib";
import { buildGallery, TILES } from "./gallery.mjs";

const dirs = [];
const temp = () => { const d = mkdtempSync(join(tmpdir(), "gallery-")); dirs.push(d); return d; };
test.after(() => dirs.forEach((d) => rmSync(d, { recursive: true, force: true })));

const svgs = (dir) => Object.fromEntries(readdirSync(dir).filter((f) => f.endsWith(".svg")).map((f) => [f, readFileSync(join(dir, f), "utf8")]));
const index = (dir) => JSON.parse(readFileSync(join(dir, "gallery.json"), "utf8"));

let first, second;
test.before(async () => {
  first = temp(); second = temp();
  await buildGallery({ outDir: first });
  await buildGallery({ outDir: second });
});

test("every tile is drawn in light and dark, the same bytes on every run", () => {
  const a = svgs(first);
  assert.deepEqual(Object.keys(a).sort(), TILES.flatMap((t) => [`${t.id}-dark.svg`, `${t.id}-light.svg`]).sort());
  assert.deepEqual(a, svgs(second));
  const strip = (rows) => rows.map(({ ms, ...rest }) => rest);
  assert.deepEqual(strip(index(first)), strip(index(second)));
});

test("each SVG is small enough for a README", () => {
  for (const [name, svg] of Object.entries(svgs(first))) {
    const kb = gzipSync(svg).length / 1024;
    assert.ok(kb < 60, `${name} is ${kb.toFixed(1)} kB gzipped`);
  }
});

test("gallery.json gives each tile's graph and measures", () => {
  const rows = index(first);
  assert.equal(rows.length, TILES.length);
  for (const r of rows) {
    for (const k of ["tile", "preset", "drawnAs", "graph", "nodes", "edges", "crossings", "overlaps", "ms"]) assert.ok(k in r, `${r.tile} has ${k}`);
    assert.ok(r.nodes > 0 && r.edges > 0, r.tile);
  }
});

test("a preset the package does not have is skipped, the others are still drawn", async () => {
  const out = temp();
  const tiles = [{ id: "nope", preset: "springs-unbuilt", graph: "sample" }, TILES[0]];
  const { written, skipped } = await buildGallery({ outDir: out, tiles });
  assert.deepEqual(skipped.map((s) => s.tile), ["nope"]);
  assert.ok(skipped[0].reason.length > 0);
  assert.deepEqual(written.sort(), [`${TILES[0].id}-dark.svg`, `${TILES[0].id}-light.svg`]);
});

test("the tree tile fills its frame instead of drawing a strip", () => {
  const svg = readFileSync(join(first, "tree-light.svg"), "utf8");
  const ys = [...svg.matchAll(/<circle cx="[\d.]+" cy="([\d.]+)"/g)].map((m) => Number(m[1]));
  // the drawing area is 292 px tall (360 less the label row and padding); a one-row tree of 380 nodes uses about 30
  assert.ok(Math.max(...ys) - Math.min(...ys) > 150, `tree spans ${Math.max(...ys) - Math.min(...ys)} px of 292`);
});

test("trees are drawn root at the top: kosmeo's y points up, SVG's down", () => {
  const svg = readFileSync(join(first, "tree-light.svg"), "utf8");
  const ys = [...svg.matchAll(/<circle cx="[\d.]+" cy="([\d.]+)"/g)].map((m) => Number(m[1]));
  const g = JSON.parse(readFileSync(new URL("../docs/assets/graphs/folders.json", import.meta.url), "utf8"));
  // in 2D the circles are drawn in node order, so the root's circle is ys[root]
  assert.equal(ys.length, g.nodeType.length);
  assert.equal(ys[g.root], Math.min(...ys), `root at ${ys[g.root]}, top node at ${Math.min(...ys)}`);
});

test("the script holds no colour of its own: every colour comes from the tokens", () => {
  const source = readFileSync(new URL("./gallery.mjs", import.meta.url), "utf8");
  assert.equal(source.match(/#[0-9a-f]{3,8}\b/gi), null);
});
