import assert from "node:assert/strict";
import { test } from "node:test";
import { graphsOf, TRIAL, type Family } from "./matrix.ts";

const family: Family = {
  name: "force",
  dims: 2,
  presets: ["classic"],
  generated: ["gnm", "mesh"],
  real: ["ams"],
  shapes: ["dense"],
  overlaps: "overlaps",
  rivals: { javascript: [], native: [], python: [] },
};

test("a family runs its kinds at every size, and its other shapes at their own sizes", () => {
  const mode = { ...TRIAL, sizes: [100, 1_000], shapeSizes: [500], kinds: 1, real: true };

  assert.deepEqual(graphsOf(family, mode), ["gnm-100", "gnm-1000", "dense-500", "ams"]);
});

test("a family without other shapes runs on its kinds alone", () => {
  const mode = { ...TRIAL, sizes: [100], shapeSizes: [500], kinds: 2, real: false };

  assert.deepEqual(graphsOf({ ...family, shapes: undefined }, mode), ["gnm-100", "mesh-100"]);
});

test("a large kind runs even past the first kinds, its large size last", () => {
  const mode = { ...TRIAL, sizes: [100], largeSizes: [50_000], kinds: 1, real: false };
  const large = { ...family, shapes: undefined, large: ["mesh"] };

  assert.deepEqual(graphsOf(large, mode), ["gnm-100", "mesh-100", "mesh-50000"]);
});
