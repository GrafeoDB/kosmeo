// The kit's bundle budget: the kit's own files in dist/ (the views' chunks, style.css, the declarations), gzipped at
// level 9, summed, against `sizeBudget` in package.json. The engine's files are kosmeo's, under kosmeo's own size gate,
// so an engine change doesn't move this budget. Run after the build.
import { readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

// kosmeo_bg.wasm, and the two workers that bundle kosmeo's glue (engine-wasm) and its JS build (engine-js)
const ENGINE = /^(kosmeo_bg\.wasm|engine-(wasm|js)\.worker-[\w-]+\.js)$/;

/** Whether the budget counts a file of dist/, by its path under dist/: every file but the engine's. */
export function counted(path: string): boolean {
  return !ENGINE.test(path.replaceAll("\\", "/"));
}

if (import.meta.main) {
  const view = fileURLToPath(new URL("..", import.meta.url));
  const dist = join(view, "dist");
  const budget: number = JSON.parse(readFileSync(join(view, "package.json"), "utf8")).sizeBudget;
  const paths = readdirSync(dist, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => relative(dist, join(entry.parentPath, entry.name)));
  const left = paths.filter((path) => !counted(path));
  // The engine's three files are in every build: a rename of one would otherwise put it in the count unnoticed
  if (left.length !== 3) {
    console.error(`kosmeo-view's size check expects the engine's 3 files in dist/, found ${left.length}: ${left.join(", ")}`);
    process.exit(1);
  }
  const bytes = paths.filter(counted).reduce((sum, path) => sum + gzipSync(readFileSync(join(dist, path)), { level: 9 }).length, 0);

  console.log(`kosmeo-view dist (the engine's files apart): ${bytes} bytes gzipped, budget ${budget}`);
  if (!(bytes <= budget)) {
    console.error(`kosmeo-view's dist is over its budget by ${bytes - budget} bytes`);
    process.exit(1);
  }
}
