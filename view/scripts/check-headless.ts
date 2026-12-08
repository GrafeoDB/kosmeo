// kosmeo-view/headless runs without a renderer: dist/headless.js and every chunk it imports, followed, may import no
// React, Sigma, three.js, UI SDK or CSS. Run after the build.
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";

const RENDERERS = /^(react|react-dom|sigma|@sigma\/|three|@ui-sdk\/)/;
const IMPORT = /(?:import|export)[^"'`;]*?from\s*["']([^"']+)["']|import\s*\(?\s*["']([^"']+)["']/g;

/** What a built file imports from outside the views or as CSS, following its relative imports; `seen` stops a cycle. */
export function rendererImports(file: string, read: (path: string) => string, seen = new Set<string>()): string[] {
  if (seen.has(file)) return [];
  seen.add(file);
  const found: string[] = [];
  for (const [, from, bare] of read(file).matchAll(IMPORT)) {
    const specifier = from ?? bare;
    if (specifier.endsWith(".css") || RENDERERS.test(specifier)) found.push(`${file} -> ${specifier}`);
    else if (specifier.startsWith(".")) found.push(...rendererImports(join(dirname(file), specifier), read, seen));
  }
  return found;
}

if (import.meta.main) {
  const dist = new URL("../dist", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1");
  const found = rendererImports(join(dist, "headless.js"), (path) => readFileSync(path, "utf8"));
  if (found.length > 0) {
    console.error(`kosmeo-view/headless imports a renderer or CSS:\n${found.join("\n")}`);
    process.exit(1);
  }
  console.log("kosmeo-view/headless: no renderer or CSS imports");
}
