// node --test scripts/gallery.test.ts   (after build-wasm: the gallery draws with the built package)
import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { gzipSync } from "node:zlib";
import { buildGallery, oblique, TILES, type Tile } from "./gallery.ts";

const dirs: string[] = [];
const temp = () => { const d = mkdtempSync(join(tmpdir(), "gallery-")); dirs.push(d); return d; };
test.after(() => dirs.forEach((d) => rmSync(d, { recursive: true, force: true })));

const svgs = (dir: string): Record<string, string> => Object.fromEntries(readdirSync(dir).filter((f) => f.endsWith(".svg")).map((f) => [f, readFileSync(join(dir, f), "utf8")]));
const index = (dir: string): Record<string, any>[] => JSON.parse(readFileSync(join(dir, "gallery.json"), "utf8"));

let first: string, second: string;
test.before(async () => {
  first = temp(); second = temp();
  await buildGallery({ outDir: first });
  await buildGallery({ outDir: second });
});

test("every tile is drawn in light and dark, the same bytes on every run", () => {
  const a = svgs(first);
  assert.deepEqual(Object.keys(a).sort(), TILES.flatMap((t) => [`${t.id}-dark.svg`, `${t.id}-light.svg`]).sort());
  assert.deepEqual(a, svgs(second));
  const strip = (rows: Record<string, any>[]) => rows.map(({ ms, ...rest }) => rest);
  assert.deepEqual(strip(index(first)), strip(index(second)));
});

test("each SVG is small enough for a README", () => {
  for (const [name, svg] of Object.entries(svgs(first))) {
    const kb = gzipSync(svg).length / 1024;
    assert.ok(kb < 60, `${name} is ${kb.toFixed(1)} kB gzipped`);
  }
});

test("each tile carries its caption as a text line at the bottom, light and dark", () => {
  const all = svgs(first);
  for (const tile of TILES) for (const mode of ["light", "dark"]) {
    const svg = all[`${tile.id}-${mode}.svg`];
    const line = svg.match(/<text class="caption"[^>]*>([^<]*)<\/text>/);
    assert.ok(line, `${tile.id}-${mode} has a caption line`);
    assert.equal(line[1].replace(/&amp;/g, "&").replace(/&#39;/g, "'"), tile.caption);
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
  const tiles: Tile[] = [{ id: "nope", preset: "springs-unbuilt", graph: "sample", caption: "nope" }, TILES[0]];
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

test("no node is drawn invisible: a faded node keeps its fade", () => {
  for (const [name, svg] of Object.entries(svgs(first))) {
    const fades = [...svg.matchAll(/opacity="([\d.]+)"/g)].map((m) => Number(m[1]));
    assert.ok(fades.every((o) => o > 0), `${name} has a node at opacity 0`);
  }
});

test("3D rows give crossings as unmeasured, not as 0", () => {
  for (const r of index(first)) {
    if (TILES.find((t) => t.id === r.tile)?.options?.dimensions === 3) assert.equal(r.crossings, null, r.tile);
    else assert.equal(typeof r.crossings, "number", r.tile);
  }
});

test("the script holds no colour of its own: every colour comes from the tokens", () => {
  const source = readFileSync(new URL("./gallery.ts", import.meta.url), "utf8");
  // hex, rgb() and hsl() literals, and quoted CSS colour names
  const colour = /#[0-9a-f]{3,8}\b|\b(rgba?|hsla?)\(\s*\d|["'`](white|black|red|green|blue|gray|grey|orange|purple|yellow|teal|navy|silver)["'`]/gi;
  assert.equal(source.match(colour), null);
});

test("3D is seen from one oblique view: a turn and a tilt, nothing stretched", () => {
  const centre = [1, 2, 3];
  for (const q of [[4, 2, 3], [1, 7, 3], [1, 2, -5], [-3, 5, 9]]) {
    const seen = oblique(q, centre);
    const length = (v: number[]) => Math.hypot(...v);
    assert.ok(Math.abs(length(seen) - length(q.map((v, k) => v - centre[k]))) < 1e-9, `${q}`);
  }
  // straight above the centre stays straight above it, drawn up
  const [x, y] = oblique([1, 7, 3], centre);
  assert.ok(Math.abs(x) < 1e-9 && y > 0);
  // the turn is 30 degrees about the vertical, the tilt 35 degrees towards the viewer: x and z land where they should,
  // depth and sign included, so neither an identity nor another angle passes
  const [turn, tilt] = [Math.PI / 6, (35 * Math.PI) / 180];
  const near = (seen: number[], expected: number[], label: string) => seen.forEach((v, k) => assert.ok(Math.abs(v - expected[k]) < 1e-9, `${label}: ${seen}`));
  near(oblique([2, 2, 3], centre), [Math.cos(turn), Math.sin(turn) * Math.sin(tilt), -Math.sin(turn) * Math.cos(tilt)], "x");
  near(oblique([1, 2, 4], centre), [Math.sin(turn), -Math.cos(turn) * Math.sin(tilt), Math.cos(turn) * Math.cos(tilt)], "z");
});
