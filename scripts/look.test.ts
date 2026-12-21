// node --test scripts/look.test.ts
import { test } from "node:test";
import assert from "node:assert/strict";
import { lookIndex, lookTiles, type Row } from "./look.ts";

test("the tiles are the graphs above the size, per preset and dimension, options on kosmeo only", () => {
  const tiles = lookTiles([{ folder: "a", nodes: 300 }, { folder: "b", nodes: 301 }], ["kosmeo", "classic"], [2, 3], 300, { gravity: 0.04 });
  assert.deepEqual(tiles.map((t) => t.id), ["b-kosmeo-2d", "b-kosmeo-3d", "b-classic-2d", "b-classic-3d"]);
  assert.ok(tiles.every((t) => t.graph === "b/graph"));
  assert.deepEqual(tiles.map((t) => t.options), [{ gravity: 0.04 }, { gravity: 0.04, dimensions: 3 }, {}, { dimensions: 3 }]);
});

test("the index names each tile and marks a tile drawn as another preset", () => {
  const row = (tile: string, preset: string, drawnAs: string): Row => ({ tile, preset, drawnAs, graph: "b", nodes: 301, crossings: 5, overlaps: 0, ms: 9 });
  const index = lookIndex([row("b-kosmeo-2d", "kosmeo", "classic"), row("b-classic-3d", "classic", "classic")], "Looks");
  assert.match(index, /\| \[b-kosmeo-2d\]\(b-kosmeo-2d-light\.svg\) \| b \| 301 \| kosmeo \| 2D \| \*\*classic\*\* \| 5 \| 0 \| 9 \|/);
  assert.match(index, /\| classic \| 3D \| classic \|/);
  assert.match(index, /!\[b-classic-3d\]\(b-classic-3d-light\.svg\)/);
});
