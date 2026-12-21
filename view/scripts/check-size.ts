// The kit's bundle budget: what a browser loads of the kit's own dist/ (the views' chunks and style.css), gzipped at
// level 9, in two groups, each against its own ceiling in package.json's `sizeBudget`. 3d is the chunk GraphView3D
// imports when it mounts (the one built from src/graph3d/scene3d.ts) and every chunk only it reaches; core is every
// other counted file, what a 2D app loads. The groups come from the built chunks' own imports from that one name, never
// from a list of files, so a new chunk lands in its group by itself, and a chunk 2D shares with 3D counts in core.
// The engine's two workers are left out: each is the views' run loop over kosmeo, and the app's bundler builds kosmeo
// into it from the app's own copy, under kosmeo's own size gate; a worker over WORKER_BYTES has kosmeo built in, and
// fails. The ceilings are final: at one, the kit gets smaller, the number is never raised. The declarations never reach a browser, and
// styles.js's copy of style.css is the same CSS for an app that loads it that way: only its own code counts.
// CI's Kit job is the authority: it runs Node 24, and a machine on Node 22 (or another zlib) can gzip a few bytes off,
// so outside CI a group up to LOCAL_BAND bytes over its ceiling warns instead of failing. Run after the build.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

// The two workers, on kosmeo's WASM build (engine-wasm) and on its plain-JS build (engine-js, for kosmeo-view/js-engine)
const ENGINE = /^engine-(wasm|js)\.worker-[\w-]+\.js$/;
/** The most a worker may weigh, raw: the run loop is under 5 kB, kosmeo's glue alone 90 kB. */
const WORKER_BYTES = 16_000;
// The chunk Vite names after the 3D module, src/graph3d/scene3d.ts
const SCENE = /^scene3d-[\w-]+\.js$/;
// A chunk's own imports: `from "./x.js"` (imports and re-exports), `import "./x.js"` and `import("./x.js")`
const IMPORT = /(?:\bfrom|\bimport)\s*\(?\s*"\.\/([^"]+\.js)"/g;

/** How many bytes over its ceiling a group may be outside CI before the check fails: the gzip spread between runners. */
export const LOCAL_BAND = 32;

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

/** The kit's chunks a chunk imports, statically or dynamically, by name, each once; packages and workers are not. */
export function importsOf(code: string): string[] {
  return [...new Set(Array.from(code.matchAll(IMPORT), (match) => match[1]))];
}

/** The one 3D chunk among these paths of dist/, or null when there is none or more than one. */
export function sceneChunk(paths: readonly string[]): string | null {
  const scenes = paths.filter((path) => SCENE.test(path));
  return scenes.length === 1 ? scenes[0] : null;
}

/**
 * The 3d group: `scene` and every chunk it reaches that no root (a chunk nothing imports) reaches without passing
 * through `scene`. A chunk 2D shares with 3D stays out, in core.
 */
export function threeD(imports: ReadonlyMap<string, readonly string[]>, scene: string): Set<string> {
  const reach = (from: string[], skip?: string) => {
    const seen = new Set<string>();
    for (let stack = from; stack.length > 0;) {
      const chunk = stack.pop()!;
      if (chunk === skip || seen.has(chunk)) continue;
      seen.add(chunk);
      stack.push(...(imports.get(chunk) ?? []));
    }
    return seen;
  };
  const imported = new Set([...imports.values()].flat());
  const without = reach(
    [...imports.keys()].filter((chunk) => !imported.has(chunk)),
    scene,
  );
  return new Set([...reach([scene])].filter((chunk) => !without.has(chunk)));
}

/** A group's verdict: over its ceiling fails, except outside CI within LOCAL_BAND bytes, which warns. */
export function verdict(bytes: number, ceiling: number, ci: boolean): "pass" | "warn" | "fail" {
  if (bytes <= ceiling) return "pass";
  return !ci && bytes - ceiling <= LOCAL_BAND ? "warn" : "fail";
}

if (import.meta.main) {
  const view = fileURLToPath(new URL("..", import.meta.url));
  const dist = join(view, "dist");
  const budget: Record<string, unknown> | undefined = JSON.parse(readFileSync(join(view, "package.json"), "utf8")).sizeBudget;
  const [core, three] = [budget?.core, budget?.["3d"]];
  if (typeof core !== "number" || typeof three !== "number") {
    console.error('kosmeo-view\'s size check expects `sizeBudget` in package.json as { "core": <bytes>, "3d": <bytes> }');
    process.exit(1);
  }
  const ceilings = { core, "3d": three };
  const paths = readdirSync(dist, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => relative(dist, join(entry.parentPath, entry.name)).replaceAll("\\", "/"));
  const engine = paths.filter((path) => ENGINE.test(path));
  // The two workers are in every build: a rename of one would otherwise put it in the count unnoticed
  if (engine.length !== 2) {
    console.error(`kosmeo-view's size check expects the engine's 2 workers in dist/, found ${engine.length}: ${engine.join(", ")}`);
    process.exit(1);
  }
  const heavy = engine.filter((path) => statSync(join(dist, path)).size > WORKER_BYTES);
  if (heavy.length > 0) {
    console.error(`kosmeo-view's workers must leave kosmeo to the app's bundler (a bare import), but ${heavy.join(", ")} is over ${WORKER_BYTES} bytes`);
    process.exit(1);
  }
  const styles = withoutCss(readFileSync(join(dist, "styles.js"), "utf8"), readFileSync(join(dist, "style.css"), "utf8"));
  if (styles === null) {
    console.error("kosmeo-view's size check finds no copy of style.css in styles.js, so it can't tell its code from its CSS");
    process.exit(1);
  }
  const chunks = paths.filter((path) => counted(path) && path.endsWith(".js") && !path.includes("/"));
  const scene = sceneChunk(chunks);
  if (scene === null) {
    const found = chunks.filter((path) => SCENE.test(path));
    console.error(`kosmeo-view's size check expects one scene3d chunk in dist/, found ${found.length}: ${found.join(", ")}`);
    process.exit(1);
  }
  const imports = new Map(chunks.map((path) => [path, importsOf(readFileSync(join(dist, path), "utf8"))]));
  const in3d = threeD(imports, scene);

  const read = (path: string) => (path === "styles.js" ? Buffer.from(styles) : readFileSync(join(dist, path)));
  const sizes = new Map(paths.filter(counted).map((path) => [path, gzipSync(read(path), { level: 9 }).length]));
  const groups = { core: [...sizes.keys()].filter((path) => !in3d.has(path)), "3d": [...in3d] };
  const what = { core: "what a 2D app loads, the engine's files apart", "3d": groups["3d"].join(", ") };
  let failed = false;
  for (const name of ["core", "3d"] as const) {
    const bytes = groups[name].reduce((sum, path) => sum + sizes.get(path)!, 0);
    const ceiling = ceilings[name];
    console.log(`kosmeo-view ${name} (${what[name]}): ${bytes} bytes gzipped, ceiling ${ceiling}`);
    const result = verdict(bytes, ceiling, !!process.env.CI);
    if (result === "warn") console.warn(`  ${name} is ${bytes - ceiling} bytes over on this runner, within the ${LOCAL_BAND}-byte band: CI's Kit job decides`);
    if (result !== "fail") continue;
    failed = true;
    console.error(`  ${name} is over its ceiling by ${bytes - ceiling} bytes: make it smaller, the ceiling is final`);
    for (const path of [...groups[name]].sort((a, b) => sizes.get(b)! - sizes.get(a)!)) console.error(`    ${path}: ${sizes.get(path)}`);
  }
  if (failed) process.exit(1);
}
