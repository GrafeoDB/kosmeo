// kosmeo-view/headless runs without a renderer: dist/headless.js and every chunk it imports, followed, may import no
// React, Sigma, three.js, UI SDK or CSS. kosmeo-view/parts shows no graph: dist/parts.js may import no graphology,
// Sigma or three.js. Run after the build.
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";

const RENDERERS = /^(react|react-dom|sigma|@sigma\/|three|@ui-sdk\/)|\.css$/;
export const GRAPH_LIBRARIES = /^(graphology|sigma|@sigma\/|three)/;
const IMPORT = /(?:import|export)[^"'`;]*?from\s*["']([^"']+)["']|import\s*\(?\s*["']([^"']+)["']/g;

/** What a built file imports that `banned` matches, following its relative imports; `seen` stops a cycle. */
export function rendererImports(file: string, read: (path: string) => string, banned = RENDERERS, seen = new Set<string>()): string[] {
  if (seen.has(file)) return [];
  seen.add(file);
  const found: string[] = [];
  for (const [, from, bare] of read(file).matchAll(IMPORT)) {
    const specifier = from ?? bare;
    if (banned.test(specifier)) found.push(`${file} -> ${specifier}`);
    else if (specifier.startsWith(".") && !specifier.endsWith(".css")) found.push(...rendererImports(join(dirname(file), specifier), read, banned, seen));
  }
  return found;
}

if (import.meta.main) {
  const dist = new URL("../dist", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1");
  const read = (path: string) => readFileSync(path, "utf8");
  const found = rendererImports(join(dist, "headless.js"), read);
  const graph = rendererImports(join(dist, "parts.js"), read, GRAPH_LIBRARIES);
  if (found.length > 0) console.error(`kosmeo-view/headless imports a renderer or CSS:\n${found.join("\n")}`);
  if (graph.length > 0) console.error(`kosmeo-view/parts imports a graph library:\n${graph.join("\n")}`);
  if (found.length > 0 || graph.length > 0) process.exit(1);
  console.log("kosmeo-view/headless: no renderer or CSS imports; kosmeo-view/parts: no graph library");
}
