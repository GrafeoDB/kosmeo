// node --test scripts/examples.test.ts   (reads examples/ only: no build needed)
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { TILES } from "./gallery.ts";

const EXAMPLES = fileURLToPath(new URL("../examples/", import.meta.url));
const json = (...path: string[]) => JSON.parse(readFileSync(join(EXAMPLES, ...path), "utf8"));

test("every gallery tile has its recipe and its light and dark images in examples/<graph>/", () => {
  const files = TILES.flatMap((t) => [`${t.id}.json`, `${t.id}-light.svg`, `${t.id}-dark.svg`].map((f) => `${t.graph}/${f}`));
  assert.deepEqual(files.filter((f) => !existsSync(join(EXAMPLES, f))), []);
});

test("each gallery tile's recipe draws the tile the list names: preset, caption, colouring, main node and options", () => {
  for (const t of TILES) {
    const r = json(t.graph, `${t.id}.json`), g = json(t.graph, "graph.json");
    const { mainNode, ...options } = r.options;
    const main = t.main === "root" ? g.root : t.main ? g.labels.indexOf(t.main) : undefined;
    assert.deepEqual(
      { name: r.name, preset: r.preset, caption: r.about, spectrum: r.spectrum, mainNode, options },
      { name: t.id, preset: t.preset, caption: t.caption, spectrum: t.spectrum, mainNode: main, options: { ...t.options, seed: 7 } },
      t.id,
    );
  }
});
