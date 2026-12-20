// Draws presets side by side on every example graph above a size, with the gallery's renderer and the built package
// (run scripts/build-wasm first), to compare their looks: kosmeo against classic on the large graphs by default.
//   node scripts/look.ts [--out DIR] [--presets kosmeo,classic] [--min 300] [--dims 2,3] [--options JSON]
// Writes the light and dark SVGs, look.json (the gallery's rows) and index.md (each tile's drawn as, crossings,
// overlaps and ms, then the images). --options sets options on the kosmeo tiles only, so the others stay the reference.
import { copyFileSync, existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { buildGallery, type Tile } from "./gallery.ts";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const EXAMPLES = join(ROOT, "examples");

/** One tile per graph above `min` nodes, preset and dimension, in that order; `options` go to the kosmeo tiles. */
export function lookTiles(graphs: { folder: string; nodes: number }[], presets: string[], dims: number[], min: number, options: Record<string, unknown> = {}): Tile[] {
  return graphs.filter((g) => g.nodes > min).flatMap((g) => presets.flatMap((preset) => dims.map((d) => ({
    id: `${g.folder}-${preset}-${d}d`,
    preset,
    graph: `${g.folder}/graph`,
    options: { ...(preset === "kosmeo" ? options : {}), ...(d === 3 ? { dimensions: 3 as const } : {}) },
    caption: `${preset} · ${d}D · ${g.folder}`,
  }))));
}

/** A row of gallery.json. */
export interface Row { tile: string; preset: string; drawnAs: string; graph: string; nodes: number; crossings: number | null; overlaps: number; ms: number }

/** The index: a table of every tile, a tile drawn as another preset in bold, then each graph's light images in a row. */
export function lookIndex(rows: Row[], title: string): string {
  const dims = (r: Row) => (r.tile.endsWith("-3d") ? "3D" : "2D");
  const lines = [`# ${title}`, "", "| Image | Graph | Nodes | Preset | Dimension | Drawn as | Crossings | Overlaps | ms |", "| --- | --- | --- | --- | --- | --- | --- | --- | --- |"];
  for (const r of rows) {
    const as = r.drawnAs === r.preset ? r.drawnAs : `**${r.drawnAs}**`;
    lines.push(`| [${r.tile}](${r.tile}-light.svg) | ${r.graph} | ${r.nodes} | ${r.preset} | ${dims(r)} | ${as} | ${r.crossings ?? "not measured"} | ${r.overlaps} | ${r.ms} |`);
  }
  for (const graph of [...new Set(rows.map((r) => r.graph))]) {
    lines.push("", `## ${graph}`, "", rows.filter((r) => r.graph === graph).map((r) => `![${r.tile}](${r.tile}-light.svg)`).join(" "));
  }
  return lines.join("\n") + "\n";
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const arg = (name: string, fallback: string) => { const i = process.argv.indexOf(`--${name}`); return i > 0 ? process.argv[i + 1] : fallback; };
  const head = () => execFileSync("git", ["rev-parse", "--short", "HEAD"], { cwd: ROOT }).toString().trim();
  const out = resolve(arg("out", "") || join(ROOT, "target", "look", head()));
  const graphs = readdirSync(EXAMPLES, { withFileTypes: true })
    .filter((e) => e.isDirectory() && existsSync(join(EXAMPLES, e.name, "graph.json")))
    .map((e) => ({ folder: e.name, nodes: JSON.parse(readFileSync(join(EXAMPLES, e.name, "graph.json"), "utf8")).nodeType.length as number }))
    .sort((a, b) => a.nodes - b.nodes || a.folder.localeCompare(b.folder));
  const options = arg("options", "{}");
  const tiles = lookTiles(graphs, arg("presets", "kosmeo,classic").split(","), arg("dims", "2,3").split(",").map(Number), Number(arg("min", "300")), JSON.parse(options));
  const { skipped } = await buildGallery({ outDir: out, tiles, graphsDir: EXAMPLES });
  for (const s of skipped) console.log(`skipped ${s.tile}: ${s.reason}`);
  copyFileSync(join(out, "gallery.json"), join(out, "look.json"));
  const rows: Row[] = JSON.parse(readFileSync(join(out, "look.json"), "utf8"));
  writeFileSync(join(out, "index.md"), lookIndex(rows, `Looks${options === "{}" ? "" : `, kosmeo with ${options}`}`));
  for (const r of rows.filter((r) => r.drawnAs !== r.preset)) console.log(`${r.tile} is drawn as ${r.drawnAs}`);
  console.log(`${rows.length} tiles in ${out}`);
}
