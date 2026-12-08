import { readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

const src = path.resolve(import.meta.dirname, "../../src");
// The generated token and preset files, and the views' default palette, held by hand
const COLOUR_SOURCES = new Set([
  "styles/tokens.css",
  "theme/palette.ts",
  "presets/colour-blind.ts",
  "presets/high-contrast.ts",
  "presets/kosmeo.ts",
  "presets/neutral.ts",
  "presets/print.ts",
]);

function* walk(dir: string): Generator<string> {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) yield* walk(full);
    else if (/\.(ts|tsx|css)$/.test(entry.name)) yield full;
  }
}

describe("colour source", () => {
  it("no hex colour outside the colour sources", () => {
    const hits: string[] = [];
    let scanned = 0;
    for (const file of walk(src)) {
      scanned++;
      const rel = path.relative(src, file).split(path.sep).join("/");
      if (COLOUR_SOURCES.has(rel)) continue;
      const found = readFileSync(file, "utf8").match(/#[0-9a-fA-F]{3,8}\b/g);
      if (found) hits.push(`${rel}: ${found.join(", ")}`);
    }
    // A walk that finds nothing would pass with no hits, so it must have read the sources
    expect(scanned).toBeGreaterThan(10);
    expect(hits).toEqual([]);
  });
});
