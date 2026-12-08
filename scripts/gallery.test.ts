// node --test scripts/gallery.test.ts   (after build-wasm: the gallery draws with the built package)
import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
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
    // comanche draws every edge of its 7,920 nodes (84 kB gzipped); thinning them would change the picture
    const budget = name.startsWith("commanche-") ? 90 : 60;
    assert.ok(kb < budget, `${name} is ${kb.toFixed(1)} kB gzipped`);
  }
});

test("each tile carries its caption as two text lines at the bottom, light and dark", () => {
  const all = svgs(first);
  for (const tile of TILES) for (const mode of ["light", "dark"]) {
    const svg = all[`${tile.id}-${mode}.svg`];
    // Two lines, the preset and dimension over the dataset, big enough to read at a README's tile width
    const lines = [...svg.matchAll(/<text class="caption"[^>]*>([^<]*)<\/text>/g)].map((m) => m[1].replace(/&amp;/g, "&").replace(/&#39;/g, "'"));
    assert.equal(lines.length, 2, `${tile.id}-${mode} has two caption lines`);
    assert.equal(lines.join(" · "), tile.caption);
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

test("a tile reads its graph from graphsDir, and mainNode as an option starts the hops as main does", async () => {
  const graph = readFileSync(new URL("../docs/assets/graphs/pied-piper.json", import.meta.url), "utf8");
  const dir = temp();
  mkdirSync(join(dir, "pp"));
  writeFileSync(join(dir, "pp", "graph.json"), graph);
  const caption = "focus · 2D · Pied Piper";
  const byLabel = temp(), byIndex = temp();
  await buildGallery({ outDir: byLabel, tiles: [{ id: "t", preset: "focus", graph: "pied-piper", main: "Richard Hendricks", spectrum: "hops", caption }] });
  const mainNode = JSON.parse(graph).labels.indexOf("Richard Hendricks");
  const { skipped } = await buildGallery({ outDir: byIndex, graphsDir: dir, tiles: [{ id: "t", preset: "focus", graph: "pp/graph", options: { mainNode }, spectrum: "hops", caption }] });
  assert.deepEqual(skipped, []);
  assert.deepEqual(svgs(byIndex), svgs(byLabel));
});

// The folder tree in 2D: the gallery's own tree tiles are 3D or rows of subtrees, so the tree tests draw this one
let tree: string;
const folders = () => JSON.parse(readFileSync(new URL("../docs/assets/graphs/folders.json", import.meta.url), "utf8"));
test.before(async () => {
  const out = temp();
  await buildGallery({ outDir: out, tiles: [{ id: "tree", preset: "tree", graph: "folders", main: "root", caption: "tree · 2D · Folder tree" }] });
  tree = readFileSync(join(out, "tree-light.svg"), "utf8");
});

test("the tree tile fills its frame instead of drawing a strip", () => {
  const ys = [...tree.matchAll(/<circle cx="[\d.]+" cy="([\d.]+)"/g)].map((m) => Number(m[1]));
  // the drawing area is 240 px tall (360 less the label row, caption and padding); a one-row tree of 380 nodes uses about 30
  assert.ok(Math.max(...ys) - Math.min(...ys) > 150, `tree spans ${Math.max(...ys) - Math.min(...ys)} px of 240`);
});

test("trees are drawn root at the top: kosmeo's y points up, SVG's down", () => {
  const circles = [...tree.matchAll(/<circle cx="([\d.]+)" cy="([\d.]+)"/g)].map((m) => [Number(m[1]), Number(m[2])]);
  const g = folders();
  assert.equal(circles.length, g.nodeType.length);
  // circles are grouped by colour, not in node order: the root is the top node if as many edges end there as it has
  const [x, y] = circles.reduce((a, b) => (b[1] < a[1] ? b : a));
  const ends = [...tree.matchAll(/M([\d.-]+) ([\d.-]+)l([\d.-]+) ([\d.-]+)/g)].flatMap((m) => {
    const [x0, y0, dx, dy] = m.slice(1).map(Number);
    return [[x0, y0], [Math.round((x0 + dx) * 10) / 10, Math.round((y0 + dy) * 10) / 10]];
  });
  const degree = g.edges.flat().filter((v: number) => v === g.root).length;
  assert.ok(degree > 1);
  assert.equal(ends.filter(([ex, ey]) => ex === x && ey === y).length, degree, `top node at (${x}, ${y})`);
});

test("no node is drawn invisible: a faded node keeps its fade", () => {
  for (const [name, svg] of Object.entries(svgs(first))) {
    // a fade is drawn as a class style (opacity:0.4) or an attribute (opacity="0.4")
    const fades = [...svg.matchAll(/opacity[:=]"?([\d.]+)/g)].map((m) => Number(m[1]));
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
