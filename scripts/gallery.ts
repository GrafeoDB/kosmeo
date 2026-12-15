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
const W = 480, H = 360, PAD = 16, TOP = 40, CAPTION = 52;

export interface Tile {
  id: string;
  preset: string;
  /** A file of docs/assets/graphs, without .json. */
  graph: string;
  /** Options set on the package's Options by name; `dimensions` 3 draws the tile from the oblique view. */
  options?: { dimensions?: 2 | 3; [name: string]: unknown };
  main?: string;
  /** Colour by a value on a green-to-blue ramp instead of by type: hops from the main node, degree, distance from
   *  the centre, or position along the layout's long axis. */
  spectrum?: "hops" | "degree" | "radius" | "sweep";
  /** Shown under the tile: the preset, its 3D form or hide in brackets, the dimension and the dataset. */
  caption: string;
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
  // Steven's 24 in display order: each same-dataset pair starts at an index 0 or 4 mod 6, so it stays on one row
  // in both the README's 2 columns and the site's 3
  { id: "sample-kosmeo", preset: "kosmeo", graph: "sample", caption: "kosmeo · 2D · Pied Piper sample" },
  { id: "dolphins-kosmeo-3d", preset: "kosmeo", graph: "dolphins", options: { dimensions: 3 }, caption: "kosmeo · 3D · Dolphins of Doubtful Sound" },
  { id: "commanche-multilevel-3d-spectrum", preset: "multilevel", graph: "commanche", options: { dimensions: 3 }, spectrum: "sweep", caption: "multilevel · 3D · Comanche helicopter" },
  { id: "jagmesh1-stress-3d-spectrum", preset: "stress", graph: "jagmesh1", options: { dimensions: 3 }, spectrum: "sweep", caption: "stress · 3D · jagmesh1 mesh" },
  { id: "counties-multilevel-spectrum", preset: "multilevel", graph: "counties", spectrum: "sweep", caption: "multilevel · 2D · US county adjacency" },
  { id: "counties-grouped", preset: "grouped", graph: "counties", caption: "grouped · 2D · US county adjacency" },
  { id: "lesmis-circle", preset: "circle", graph: "lesmis", caption: "circle · 2D · Les Misérables" },
  { id: "lesmis-circle-3d", preset: "circle", graph: "lesmis", options: { dimensions: 3 }, caption: "circle (ball) · 3D · Les Misérables" },
  { id: "karate-classic", preset: "classic", graph: "karate", caption: "classic · 2D · Zachary's karate club" },
  { id: "languages-layered", preset: "layered", graph: "languages", main: "root", caption: "layered · 2D · Programming-language influence" },
  { id: "reactome-balloon", preset: "balloon", graph: "reactome", main: "root", caption: "balloon · 2D · Human pathways (Reactome)" },
  { id: "reactome-radial-3d", preset: "radial", graph: "reactome", main: "root", options: { dimensions: 3 }, caption: "radial (onion) · 3D · Human pathways (Reactome)" },
  { id: "sicilian-tree", preset: "tree", graph: "sicilian", main: "root", options: { subtreeRows: "auto" }, caption: "tree · 2D · Sicilian Defence openings" },
  { id: "pied-piper-focus-spectrum", preset: "focus", graph: "pied-piper", main: "Richard Hendricks", spectrum: "hops", caption: "focus · 2D · Pied Piper" },
  { id: "ams-focus-3d", preset: "focus", graph: "ams", main: "AMS", options: { dimensions: 3 }, caption: "focus (orbit) · 3D · Flights from Amsterdam" },
  { id: "cldr-kosmeo-hide-3d", preset: "kosmeo", graph: "cldr", options: { dimensions: 3, hide: { node: "language" } }, caption: "kosmeo (hide) · 3D · Languages of the world's territories" },
  { id: "folders-cone", preset: "tree", graph: "folders", main: "root", options: { dimensions: 3 }, caption: "tree (cone) · 3D · Folder tree" },
  { id: "folders-stack", preset: "layered", graph: "folders", main: "root", options: { dimensions: 3 }, caption: "layered (stack) · 3D · Folder tree" },
  { id: "flavor-bi-kosmeo-hide", preset: "kosmeo", graph: "flavor-bi", options: { hide: { node: "compound" } }, caption: "kosmeo (hide) · 2.5D · Ingredients and compounds" },
  { id: "grid2000-multilevel-spectrum", preset: "multilevel", graph: "grid2000", spectrum: "radius", caption: "multilevel · 2D · Texas synthetic power grid" },
  { id: "polblogs-grouped-3d", preset: "grouped", graph: "polblogs", options: { dimensions: 3 }, caption: "grouped (islands) · 3D · Political blogs 2004" },
  { id: "primates-radial", preset: "radial", graph: "primates", main: "root", caption: "radial · 2D · Primates, to genus" },
  { id: "netscience-springs", preset: "springs", graph: "netscience", caption: "springs · 2D · Network science coauthors" },
  { id: "flare-balloon-3d-spectrum", preset: "balloon", graph: "flare", main: "root", options: { dimensions: 3 }, spectrum: "hops", caption: "balloon (bubble) · 3D · Flare class hierarchy" },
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
/** An edge as a move and a relative line: the end is the rounded start plus the difference of the rounded ends, so it
 *  lands on the same pixel as an absolute one, in fewer bytes. */
const line = (a: { x: number; y: number }, b: { x: number; y: number }) => {
  const d = (u: number, v: number) => (Math.round((Number(f1(v)) - Number(f1(u))) * 10) / 10).toString();
  return `M${f1(a.x)} ${f1(a.y)}l${d(a.x, b.x)} ${d(a.y, b.y)}`;
};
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
  const w = W - 2 * PAD - 12, h = H - TOP - CAPTION - PAD - 12;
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
// The ramp: kosmeo's green, teal, cyan and blue tokens, in order.
const RAMP = ["data-2", "primary", "data-4", "data-1"];
// A sweep runs from green on the right to turquoise blue on the left (Steven), so it stops at data-4.
const SWEEP = ["data-2", "primary", "data-4"];
function ramp(t: Tokens, v: number, stops = RAMP): string {
  const x = Math.min(0.9999, Math.max(0, v)) * (stops.length - 1), k = Math.floor(x);
  return mix(t[stops[k]], t[stops[k + 1]], x - k);
}

/** One value in [0, 1] per node for tile.spectrum, quantised to 24 steps so nodes still group by colour. */
function spectrum(tile: Tile, g: Graph, res: Drawn, pts: Point[]): Float64Array | null {
  if (!tile.spectrum) return null;
  const n = g.nodeType.length, v = new Float64Array(n), d = res.dims;
  const adj: number[][] = Array.from({ length: n }, () => []);
  for (let e = 0; e < g.edges.length; e += 2) { adj[g.edges[e]].push(g.edges[e + 1]); adj[g.edges[e + 1]].push(g.edges[e]); }
  if (tile.spectrum === "hops") {
    const set = tile.options?.mainNode;
    const start = typeof set === "number" ? set : tile.main && tile.main !== "root" ? g.labels.indexOf(tile.main) : g.root >= 0 ? g.root : 0;
    v.fill(-1); v[start] = 0; const q = [start];
    for (let h = 0; h < q.length; h++) for (const m of adj[q[h]]) if (v[m] < 0) { v[m] = v[q[h]] + 1; q.push(m); }
    let max = 0; for (const x of v) max = Math.max(max, x);
    for (let i = 0; i < n; i++) v[i] = v[i] < 0 ? 1 : v[i] / (max || 1);
  } else if (tile.spectrum === "degree") {
    const deg = adj.map((a) => Math.log1p(a.length)), max = Math.max(...deg), min = Math.min(...deg);
    for (let i = 0; i < n; i++) v[i] = (deg[i] - min) / (max - min || 1);
  } else {
    const c = [0, 1, 2].slice(0, d).map((k) => { let s = 0; for (let i = 0; i < n; i++) s += res.positions[i * d + k]; return s / n; });
    if (tile.spectrum === "radius") {
      for (let i = 0; i < n; i++) { let r = 0; for (let k = 0; k < d; k++) r += (res.positions[i * d + k] - c[k]) ** 2; v[i] = Math.sqrt(r); }
    } else { // sweep: along the long axis, found by power iteration on the covariance
      const cov = Array.from({ length: d }, () => new Float64Array(d));
      for (let i = 0; i < n; i++) for (let a = 0; a < d; a++) for (let b = 0; b < d; b++) cov[a][b] += (res.positions[i * d + a] - c[a]) * (res.positions[i * d + b] - c[b]);
      let ax = Array.from({ length: d }, (_, k) => 1 / (k + 1));
      for (let it = 0; it < 50; it++) { const nx = cov.map((row) => row.reduce((s, x, b) => s + x * ax[b], 0)); const len = Math.hypot(...nx) || 1; ax = nx.map((x) => x / len); }
      for (let i = 0; i < n; i++) { let s = 0; for (let k = 0; k < d; k++) s += (res.positions[i * d + k] - c[k]) * ax[k]; v[i] = s; }
    }
    let lo = Infinity, hi = -Infinity; for (const x of v) { lo = Math.min(lo, x); hi = Math.max(hi, x); }
    for (let i = 0; i < n; i++) v[i] = (v[i] - lo) / (hi - lo || 1);
    if (tile.spectrum === "sweep") { // orient on screen: low (green) on the right, high (blue) on the left
      let mv = 0, mx = 0, cov = 0;
      for (let i = 0; i < n; i++) { mv += v[i] / n; mx += pts[i].x / n; }
      for (let i = 0; i < n; i++) cov += (v[i] - mv) * (pts[i].x - mx);
      if (cov > 0) for (let i = 0; i < n; i++) v[i] = 1 - v[i];
    }
  }
  for (let i = 0; i < n; i++) v[i] = Math.round(v[i] * 23) / 23;
  return v;
}

  const n = g.nodeType.length, at = fit(res.positions, res.dims, n), spec = spectrum(tile, g, res, at.pts);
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
  // The caption sits in the tile, so a README can wrap the tiles as images and still name each one: two lines, the
  // preset and dimension over the dataset, at a size that still reads with the tile shown 264 px wide
  const xml = (text: string) => text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/'/g, "&#39;");
  const cut = tile.caption.lastIndexOf(" · ");
  for (const [k, line] of [tile.caption.slice(0, cut), tile.caption.slice(cut + 3)].entries()) {
    parts.push(`<text class="caption" x="${PAD}" y="${H - PAD - 24 * (1 - k)}" fill="${t.foreground}" font-family='${t["font-ui"]}' font-size="20">${xml(line)}</text>`);
  }
  // grouped: each group's region as a hairline box
  for (let b = 0; res.dims === 2 && b + 3 < res.groupBounds.length; b += 4) {
    const [ax, ay] = [at.ox + (res.groupBounds[b] - at.x0) * at.scale, at.oy + (at.y1 - res.groupBounds[b + res.dims + 1]) * at.scale];
    const [bx, by] = [at.ox + (res.groupBounds[b + res.dims] - at.x0) * at.scale, at.oy + (at.y1 - res.groupBounds[b + 1]) * at.scale];
    parts.push(`<rect x="${f1(ax - 6)}" y="${f1(ay - 6)}" width="${f1(bx - ax + 12)}" height="${f1(by - ay + 12)}" rx="3" fill="none" stroke="${t["border-strong"]}"/>`);
  }
  let near = "", far = "";
  for (let e = 0; e < g.edges.length; e += 2) {
    const a = g.edges[e], b = g.edges[e + 1], pa = p(a), pb = p(b);
    const seg = line(pa, pb);
    if (hidden(a) || hidden(b) || (res.dims === 3 && Math.min(at.pts[a].depth, at.pts[b].depth) < 0.5)) far += seg; else near += seg;
  }
  const edgeOpacity = n > 500 ? 0.28 : 0.5;
  if (far) parts.push(`<path d="${far}" stroke="${t["edge-strong"]}" stroke-opacity="${(edgeOpacity / 2.5).toFixed(2)}" fill="none"/>`);
  if (near) parts.push(`<path d="${near}" stroke="${t["edge-strong"]}" stroke-opacity="${edgeOpacity}" fill="none"/>`);
  // Links through the hidden layer, solid and light as the views draw them
  let through = "";
  for (let d = 0; d + 2 < res.derived.length; d += 3) { const pa = p(res.derived[d]), pb = p(res.derived[d + 1]); through += line(pa, pb); }
  if (through) parts.push(`<path d="${through}" stroke="${t["edge-strong"]}" stroke-width=".5" stroke-opacity="${edgeOpacity / 2}" fill="none"/>`);
  // nodes, far to near, grouped by colour and fade
  const order = [...Array(n).keys()].sort((a, b) => at.pts[a].depth - at.pts[b].depth || a - b);
  // One class per fill, stroke and fade: a 3D tile changes style at almost every node (drawn far to near), and a
  // class keeps that from repeating the colours on each group (the large tiles stay within a README's budget)
  let open = "", run = "";
  const styles = new Map<string, string>();
  const flush = () => { if (run) parts.push(open + run + "</g>"); run = ""; };
  for (const i of order) {
    const c = spec ? ramp(t, spec[i], tile.spectrum === "sweep" ? SWEEP : RAMP) : t[`data-${(g.nodeType[i] % 8) + 1}`];
    const fade = hidden(i) ? 0.35 : res.dims === 3 ? 0.35 + 0.65 * at.pts[i].depth : 1;
    const r = res.dims === 3 ? radius * (0.7 + 0.5 * at.pts[i].depth) : radius;
    const style = `fill:${mix(t.surface, c, 0.38)};stroke:${c};stroke-width:${ring}${fade < 1 ? `;opacity:${fade.toFixed(2)}` : ""}`;
    if (!styles.has(style)) styles.set(style, `c${styles.size}`);
    const head = `<g class="${styles.get(style)}">`;
    if (head !== open) { flush(); open = head; }
    const q = p(i);
    run += `<circle cx="${f1(q.x)}" cy="${f1(q.y)}" r="${f1(r)}"/>`;
  }
  flush();
  const title = `${tile.preset} on ${g.name}, laid out by kosmeo`;
  const css = styles.size ? `<style>${[...styles].map(([style, name]) => `.${name}{${style}}`).join("")}</style>` : "";
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${W}" height="${H}" viewBox="0 0 ${W} ${H}" role="img"><title>${title}</title>${css}${parts.join("")}</svg>\n`;
}

/** Draws the tiles into outDir. */
export async function buildGallery({ outDir = OUT, tiles = TILES, graphsDir = GRAPHS }: { outDir?: string; tiles?: Tile[]; graphsDir?: string } = {}): Promise<{
  written: string[];
  skipped: { tile: string; reason: string }[];
}> {
  const tokens = readJson(join(ROOT, "docs", "assets", "tokens.json"));
  const graphs: Record<string, Graph> = {};
  const written: string[] = [], skipped: { tile: string; reason: string }[] = [], rows: object[] = [];
  mkdirSync(outDir, { recursive: true });
  for (const tile of tiles) {
    const g = (graphs[tile.graph] ??= readJson(join(graphsDir, `${tile.graph}.json`)));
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
    rows.push({ tile: tile.id, caption: tile.caption, preset: tile.preset, drawnAs: res.drawnAs, graph: g.name, nodes: g.nodeType.length, edges: g.edges.length / 2,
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
