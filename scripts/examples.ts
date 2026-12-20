// Draws examples/: each recipe of examples/<dataset>/ on that folder's graph.json, light and dark, with the gallery's
// renderer and the built package (run scripts/build-wasm first).
//   node scripts/examples.ts           writes examples/<dataset>/<recipe>-{light,dark}.svg
//   node scripts/examples.ts --check   draws them again and fails on any image that differs from the one in the folder
//   --gallery                          only the gallery's tiles (TILES of scripts/gallery.ts), with either form
import { copyFileSync, existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { buildGallery, TILES, type Tile } from "./gallery.ts";

const EXAMPLES = resolve(dirname(fileURLToPath(import.meta.url)), "..", "examples");
const check = process.argv.includes("--check");
// The other images are kept as kosmeo 0.3.0 drew them; the gallery's follow each release
const only = process.argv.includes("--gallery") ? new Set(TILES.map((t) => t.id)) : null;

const tiles: (Tile & { folder: string })[] = [];
for (const folder of readdirSync(EXAMPLES, { withFileTypes: true }).filter((e) => e.isDirectory()).map((e) => e.name).sort()) {
  for (const file of readdirSync(join(EXAMPLES, folder)).filter((f) => f.endsWith(".json") && f !== "graph.json").sort()) {
    const r = JSON.parse(readFileSync(join(EXAMPLES, folder, file), "utf8"));
    if (only && !only.has(r.name)) continue;
    tiles.push({ id: r.name, preset: r.preset, graph: `${folder}/graph`, options: r.options, spectrum: r.spectrum, caption: r.about, folder });
  }
}

const out = mkdtempSync(join(tmpdir(), "examples-"));
try {
  const { skipped } = await buildGallery({ outDir: out, tiles, graphsDir: EXAMPLES });
  for (const s of skipped) console.error(`skipped ${s.tile}: ${s.reason}`);
  const differ: string[] = [];
  for (const t of tiles) {
    for (const mode of ["light", "dark"]) {
      const name = `${t.id}-${mode}.svg`, drawn = join(out, name), kept = join(EXAMPLES, t.folder, name);
      if (!existsSync(drawn)) continue;
      if (!check) copyFileSync(drawn, kept);
      else if (!existsSync(kept) || !readFileSync(drawn).equals(readFileSync(kept))) differ.push(`${t.folder}/${name}`);
    }
  }
  for (const d of differ) console.error(`differs: ${d}`);
  console.log(`${tiles.length} recipes, ${skipped.length} skipped${check ? `, ${differ.length} images differ` : ", images written"}`);
  if (skipped.length || differ.length) process.exitCode = 1;
} finally {
  rmSync(out, { recursive: true, force: true });
}
