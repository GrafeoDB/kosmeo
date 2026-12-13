// The kit's bundle budget: what a browser loads of the kit's own dist/ (the views' chunks and style.css), gzipped at
// level 9, summed, against `sizeBudget` in package.json. The engine's files are kosmeo's, under kosmeo's own size gate,
// so an engine change doesn't move this budget. The budget is final: at it, the kit
// gets smaller, the number is never raised. The declarations never reach a browser, and styles.js's copy of
// style.css is the same CSS for an app that loads it that way: only its own code counts. Run after the build.
import { readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

// kosmeo_bg.wasm, and the two workers that bundle kosmeo's glue (engine-wasm) and its JS build (engine-js)
const ENGINE = /^(kosmeo_bg\.wasm|engine-(wasm|js)\.worker-[\w-]+\.js)$/;

/** Whether the budget counts a file of dist/, by its path under dist/: every file but the engine's and the declarations. */
export function counted(path: string): boolean {
  const file = path.replaceAll("\\", "/");
  return !ENGINE.test(file) && !file.endsWith(".d.ts");
}

/**
 * styles.js without its copy of the stylesheet: the string that is style.css (less Vite's closing marker) emptied, or
 * null when styles.js holds no such string, so a build that changes how it carries the CSS can't be counted twice.
 */
export function withoutCss(stylesJs: string, styleCss: string): string | null {
  const literal = JSON.stringify(styleCss.replace(/\n\/\*\$vite\$:\d+\*\/\n?$/, ""));
  return stylesJs.includes(literal) ? stylesJs.replace(literal, '""') : null;
}

if (import.meta.main) {
  const view = fileURLToPath(new URL("..", import.meta.url));
  const dist = join(view, "dist");
  const budget: number = JSON.parse(readFileSync(join(view, "package.json"), "utf8")).sizeBudget;
  const paths = readdirSync(dist, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => relative(dist, join(entry.parentPath, entry.name)));
  const engine = paths.filter((path) => ENGINE.test(path.replaceAll("\\", "/")));
  // The engine's three files are in every build: a rename of one would otherwise put it in the count unnoticed
  if (engine.length !== 3) {
    console.error(`kosmeo-view's size check expects the engine's 3 files in dist/, found ${engine.length}: ${engine.join(", ")}`);
    process.exit(1);
  }
  const styles = withoutCss(readFileSync(join(dist, "styles.js"), "utf8"), readFileSync(join(dist, "style.css"), "utf8"));
  if (styles === null) {
    console.error("kosmeo-view's size check finds no copy of style.css in styles.js, so it can't tell its code from its CSS");
    process.exit(1);
  }
  const read = (path: string) => (path === "styles.js" ? Buffer.from(styles) : readFileSync(join(dist, path)));
  const bytes = paths.filter(counted).reduce((sum, path) => sum + gzipSync(read(path), { level: 9 }).length, 0);

  console.log(`kosmeo-view dist as a browser loads it (the engine's files apart): ${bytes} bytes gzipped, budget ${budget}`);
  if (!(bytes <= budget)) {
    console.error(`kosmeo-view's dist is over its budget by ${bytes - budget} bytes: make it smaller, the budget is final`);
    process.exit(1);
  }
}
