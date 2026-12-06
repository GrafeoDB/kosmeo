// Draws the README and site gallery: each layout on a graph that suits it, light and dark, as SVG files laid out by
// the built package (run scripts/build-wasm first). Graphs come from docs/assets/graphs (lab/export_graphs.py),
// colours from docs/assets/tokens.json (the design tokens' kosmeo build). Same package, same bytes.
//   node scripts/gallery.ts         writes docs/assets/gallery/<tile>-{light,dark}.svg and gallery.json
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const GRAPHS = join(ROOT, "docs", "assets", "graphs");
const OUT = join(ROOT, "docs", "assets", "gallery");
const SEED = 7;
const W = 480, H = 360, PAD = 16, TOP = 40;

export interface Tile {
  id: string;
  preset: string;
  graph: "sample" | "clustered-1000" | "folders";
  /** Options set on the package's Options by name; `dimensions` 3 draws the tile from the oblique view. */
  options?: { dimensions?: 2 | 3; [name: string]: unknown };
  main?: string;
}
/** A graph of docs/assets/graphs, as lab/export_graphs.py writes it. */
interface Graph {
  name: string;
  types: string[];
  nodeType: number[];
  edges: number[];
  labels: string[];
  root: number;
}
/** One tile's layout, copied out of the package's result before it is freed. */
interface Drawn {
  ms: number;
  dims: number;
  positions: Float32Array;
  opacity: Float32Array;
  derived: Uint32Array;
  groupBounds: Float32Array;
  crossings: number;
  overlaps: number;
  drawnAs: string;
}
/** One colour mode of docs/assets/tokens.json: token name to #rrggbb. */
type Tokens = Record<string, string>;
type Point = { x: number; y: number; depth: number };
type Vec3 = [number, number, number] | number[];

export const TILES: Tile[] = [
  { id: "kosmeo", preset: "kosmeo", graph: "sample" },
  { id: "classic", preset: "classic", graph: "sample" },
  { id: "stress", preset: "stress", graph: "sample" },
  { id: "springs", preset: "springs", graph: "sample" },
  { id: "circle", preset: "circle", graph: "sample" },
  { id: "layered", preset: "layered", graph: "sample" },
  { id: "focus", preset: "focus", graph: "sample", main: "Richard" },
  { id: "grouped", preset: "grouped", graph: "sample" },
  { id: "multilevel", preset: "multilevel", graph: "clustered-1000" },
  // fitted to the tile, subtrees wrapped into rows: one row of this tree is twelve times wider than tall
  { id: "tree", preset: "tree", graph: "folders", main: "root", options: { frameWidth: W - 2 * PAD - 12, frameHeight: H - TOP - PAD - 12, subtreeRows: "auto" } },
  { id: "radial", preset: "radial", graph: "folders", main: "root" },
  { id: "balloon", preset: "balloon", graph: "folders", main: "root" },
  { id: "hide", preset: "kosmeo", graph: "sample", options: { hide: "auto" } },
  { id: "kosmeo-folders", preset: "kosmeo", graph: "folders" },
  // 3D: the same call with dimensions 3, drawn from one fixed oblique view (see VIEW)
  { id: "kosmeo-3d", preset: "kosmeo", graph: "sample", options: { dimensions: 3 } },
  { id: "classic-3d", preset: "classic", graph: "clustered-1000", options: { dimensions: 3 } },
  { id: "ball", preset: "circle", graph: "sample", options: { dimensions: 3 } },
  { id: "cone", preset: "tree", graph: "folders", main: "root", options: { dimensions: 3 } },
  { id: "stack", preset: "layered", graph: "folders", main: "root", options: { dimensions: 3 } },
  { id: "onion", preset: "radial", graph: "folders", main: "root", options: { dimensions: 3 } },
  { id: "bubble", preset: "balloon", graph: "folders", main: "root", options: { dimensions: 3 } },
  { id: "orbit", preset: "focus", graph: "sample", main: "Richard", options: { dimensions: 3 } },
  { id: "islands", preset: "grouped", graph: "clustered-1000", options: { dimensions: 3 } },
  { id: "hide-3d", preset: "kosmeo", graph: "sample", options: { dimensions: 3, hide: "auto" } },
];

// Every 3D tile is seen from the same place: turned 30 degrees about the vertical (y) axis, then tilted 35 degrees to
// look down on it, orthographic, so depth reads as offset and the shading (near brighter) tells near from far.
const VIEW = { yaw: (30 * Math.PI) / 180, pitch: (35 * Math.PI) / 180 };

/** x, y on screen (y up) and depth (larger is nearer) of a point in space, about the layout's centre. */
export function oblique([x, y, z]: Vec3, [cx, cy, cz]: Vec3): [number, number, number] {
  const [a, b, c] = [x - cx, y - cy, z - cz];
  const x1 = a * Math.cos(VIEW.yaw) + c * Math.sin(VIEW.yaw), z1 = -a * Math.sin(VIEW.yaw) + c * Math.cos(VIEW.yaw);
  return [x1, b * Math.cos(VIEW.pitch) - z1 * Math.sin(VIEW.pitch), b * Math.sin(VIEW.pitch) + z1 * Math.cos(VIEW.pitch)];
}

const readJson = (path: string) => JSON.parse(readFileSync(path, "utf8"));
// one decimal, or whole pixels on large graphs, where a tenth of a pixel only costs bytes
let f1 = (v: number) => (Math.round(v * 10) / 10).toString();
const tenth = f1, whole = (v: number) => Math.round(v).toString();

// sRGB mix of two #rrggbb token colours, for the node fill (the ring's colour at 38 % on the surface).
const rgb = (c: string) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
const mix = (a: string, b: string, t: number) => "#" + rgb(a).map((v, i) => Math.round(v + (rgb(b)[i] - v) * t).toString(16).padStart(2, "0")).join("");

// The built package, loaded on first use: its types are in pkg/index.d.ts, which this script doesn't import
let kosmeo: any;
async function engine(): Promise<any> {
  if (!kosmeo) {
    kosmeo = await import(pathToFileURL(join(ROOT, "crates", "bindings", "wasm", "pkg", "index.js")).href);
    await kosmeo.default();
  }
  return kosmeo;
}

/** Lays one tile out; throws the package's error for a preset or option it refuses. */
async function layout(tile: Tile, g: Graph): Promise<Drawn> {
  const k = await engine();
  const n = g.nodeType.length;
  const o = new k.Options();
  try {
    o.preset = tile.preset;
    o.seed = SEED;
    o.measures = true;
    o.types = g.types;
    o.nodeType = new Uint32Array(g.nodeType);
    if (tile.main === "root") o.mainNode = g.root;
    else if (tile.main) o.mainNode = g.labels.indexOf(tile.main);
    for (const [key, value] of Object.entries(tile.options ?? {})) o[key] = value;
    const t0 = performance.now();
    const r = await k.runLayout(n, new Uint32Array(g.edges), o, { frames: false });
    const ms = performance.now() - t0;
    try {
      return {
        ms, dims: tile.options?.dimensions ?? 2, positions: Float32Array.from(r.positions), opacity: Float32Array.from(r.opacity),
        derived: Uint32Array.from(r.derived), groupBounds: Float32Array.from(r.groupBounds),
        crossings: r.crossings, overlaps: r.clash, drawnAs: r.drawnAs,
      };
    } finally { r.free(); }
  } finally { o.free(); }
}

// Screen coordinates inside the frame, aspect kept; 3D is first seen from VIEW, keeping the depth. kosmeo's y points up
// and SVG's down, so y is flipped: the largest y is drawn at the top.
function fit(pos: ArrayLike<number>, dims: number, n: number) {
  if (dims === 3) {
    const centre = [0, 1, 2].map((k) => { let sum = 0; for (let i = 0; i < n; i++) sum += pos[i * 3 + k]; return sum / (n || 1); });
    const seen = new Float64Array(3 * n);
    for (let i = 0; i < n; i++) seen.set(oblique([pos[i * 3], pos[i * 3 + 1], pos[i * 3 + 2]], centre), i * 3);
    pos = seen;
  }
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity, z0 = Infinity, z1 = -Infinity;
  for (let i = 0; i < n; i++) {
    const x = pos[i * dims], y = pos[i * dims + 1];
    x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y);
    if (dims === 3) { z0 = Math.min(z0, pos[i * 3 + 2]); z1 = Math.max(z1, pos[i * 3 + 2]); }
  }
  const w = W - 2 * PAD - 12, h = H - TOP - PAD - 12;
  const s = Math.min(w / (x1 - x0 || 1), h / (y1 - y0 || 1));
  const ox = PAD + 6 + (w - (x1 - x0) * s) / 2, oy = TOP + 6 + (h - (y1 - y0) * s) / 2;
  const out: Point[] = [];
  for (let i = 0; i < n; i++) {
    const depth = dims === 3 ? (pos[i * 3 + 2] - z0) / (z1 - z0 || 1) : 1; // 0 far, 1 near
    out.push({ x: ox + (pos[i * dims] - x0) * s, y: oy + (y1 - pos[i * dims + 1]) * s, depth });
  }
  return { pts: out, scale: s, ox, oy, x0, y1 };
}

function draw(tile: Tile, g: Graph, res: Drawn, t: Tokens): string {
  const n = g.nodeType.length, at = fit(res.positions, res.dims, n);
  f1 = n > 500 ? whole : tenth;
  const hidden = (i: number) => res.opacity[i] < 1;
  // 2.5D: the hidden type sits on a lower layer, drawn a little lower and faded
  const p = (i: number) => (hidden(i) ? { x: at.pts[i].x, y: at.pts[i].y + 6 } : at.pts[i]);
  const radius = n <= 100 ? 5 : n <= 500 ? 3.2 : 2.2, ring = n <= 100 ? 2 : 1.1;
  const parts: string[] = [];
  parts.push(`<rect x=".5" y=".5" width="${W - 1}" height="${H - 1}" rx="3" fill="${t.background}" stroke="${t.border}"/>`);
  // A 3D form is named as drawn (ball, cone, ...); a preset that keeps its name in 3D says 3D
  const named = res.dims === 3 && res.drawnAs && res.drawnAs !== tile.preset ? res.drawnAs : `${tile.preset}${res.dims === 3 ? " · 3D" : ""}`;
  const label = `${named}${tile.options?.hide ? " · hide" : ""} · ${n.toLocaleString("en-US")} nodes`;
  parts.push(`<text x="${PAD}" y="26" fill="${t["muted-foreground"]}" font-family="ui-monospace,SFMono-Regular,Menlo,Consolas,monospace" font-size="12">${label}</text>`);
  // grouped: each group's region as a hairline box
  for (let b = 0; res.dims === 2 && b + 3 < res.groupBounds.length; b += 4) {
    const [ax, ay] = [at.ox + (res.groupBounds[b] - at.x0) * at.scale, at.oy + (at.y1 - res.groupBounds[b + res.dims + 1]) * at.scale];
    const [bx, by] = [at.ox + (res.groupBounds[b + res.dims] - at.x0) * at.scale, at.oy + (at.y1 - res.groupBounds[b + 1]) * at.scale];
    parts.push(`<rect x="${f1(ax - 6)}" y="${f1(ay - 6)}" width="${f1(bx - ax + 12)}" height="${f1(by - ay + 12)}" rx="3" fill="none" stroke="${t["border-strong"]}"/>`);
  }
  let near = "", far = "";
  for (let e = 0; e < g.edges.length; e += 2) {
    const a = g.edges[e], b = g.edges[e + 1], pa = p(a), pb = p(b);
    const seg = `M${f1(pa.x)} ${f1(pa.y)}L${f1(pb.x)} ${f1(pb.y)}`;
    if (hidden(a) || hidden(b) || (res.dims === 3 && Math.min(at.pts[a].depth, at.pts[b].depth) < 0.5)) far += seg; else near += seg;
  }
  const edgeOpacity = n > 500 ? 0.28 : 0.5;
  if (far) parts.push(`<path d="${far}" stroke="${t["edge-strong"]}" stroke-opacity="${(edgeOpacity / 2.5).toFixed(2)}" fill="none"/>`);
  if (near) parts.push(`<path d="${near}" stroke="${t["edge-strong"]}" stroke-opacity="${edgeOpacity}" fill="none"/>`);
  let dashed = "";
  for (let d = 0; d + 2 < res.derived.length; d += 3) { const pa = p(res.derived[d]), pb = p(res.derived[d + 1]); dashed += `M${f1(pa.x)} ${f1(pa.y)}L${f1(pb.x)} ${f1(pb.y)}`; }
  if (dashed) parts.push(`<path d="${dashed}" stroke="${t["edge-strong"]}" stroke-dasharray="3 3" fill="none"/>`);
  // nodes, far to near, grouped by colour and fade
  const order = [...Array(n).keys()].sort((a, b) => at.pts[a].depth - at.pts[b].depth || a - b);
  let open = "", run = "";
  const flush = () => { if (run) parts.push(open + run + "</g>"); run = ""; };
  for (const i of order) {
    const c = t[`data-${(g.nodeType[i] % 8) + 1}`];
    const fade = hidden(i) ? 0.35 : res.dims === 3 ? 0.35 + 0.65 * at.pts[i].depth : 1;
    const r = res.dims === 3 ? radius * (0.7 + 0.5 * at.pts[i].depth) : radius;
    const head = `<g fill="${mix(t.surface, c, 0.38)}" stroke="${c}" stroke-width="${ring}"${fade < 1 ? ` opacity="${fade.toFixed(2)}"` : ""}>`;
    if (head !== open) { flush(); open = head; }
    const q = p(i);
    run += `<circle cx="${f1(q.x)}" cy="${f1(q.y)}" r="${f1(r)}"/>`;
  }
  flush();
  const title = `${tile.preset} on ${g.name}, laid out by kosmeo`;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${W}" height="${H}" viewBox="0 0 ${W} ${H}" role="img"><title>${title}</title>${parts.join("")}</svg>\n`;
}

/** Draws the tiles into outDir. */
export async function buildGallery({ outDir = OUT, tiles = TILES }: { outDir?: string; tiles?: Tile[] } = {}): Promise<{
  written: string[];
  skipped: { tile: string; reason: string }[];
}> {
  const tokens = readJson(join(ROOT, "docs", "assets", "tokens.json"));
  const graphs: Record<string, Graph> = {};
  const written: string[] = [], skipped: { tile: string; reason: string }[] = [], rows: object[] = [];
  mkdirSync(outDir, { recursive: true });
  for (const tile of tiles) {
    const g = (graphs[tile.graph] ??= readJson(join(GRAPHS, `${tile.graph}.json`)));
    let res: Drawn;
    try { res = await layout(tile, g); } catch (e: any) {
      skipped.push({ tile: tile.id, reason: `${e?.code ?? e?.name ?? "Error"}: ${e?.message ?? e}` });
      continue;
    }
    for (const mode of ["light", "dark"]) {
      const name = `${tile.id}-${mode}.svg`;
      writeFileSync(join(outDir, name), draw(tile, g, res, tokens[mode]));
      written.push(name);
    }
    rows.push({ tile: tile.id, preset: tile.preset, drawnAs: res.drawnAs, graph: g.name, nodes: g.nodeType.length, edges: g.edges.length / 2,
      // 3D: result().crossings is not measured (the camera view's count is not in the WASM result), so null, not 0
      crossings: res.dims === 3 ? null : res.crossings, overlaps: res.overlaps, ms: Math.round(res.ms) });
  }
  writeFileSync(join(outDir, "gallery.json"), JSON.stringify(rows, null, 2) + "\n");
  return { written, skipped };
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const { written, skipped } = await buildGallery();
  for (const s of skipped) console.log(`skipped ${s.tile}: ${s.reason}`);
  console.log(`wrote ${written.length} files to ${OUT}`);
}
