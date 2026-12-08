import { describe, expect, it } from "vitest";

import { bloomSeeds, compactLayout, layoutQuality, refinePlacement, rotateToFit } from "../../src/graph/layout-quality.js";
import type { PlacedNode } from "../../src/graph/layout-quality.js";

const at = (id: string, x: number, y: number, r = 1): PlacedNode => ({ id, x, y, r });

describe("layoutQuality", () => {
  it("counts two crossing edges once", () => {
    const nodes = [at("a", 0, 0), at("b", 10, 10), at("c", 0, 10), at("d", 10, 0)];
    const q = layoutQuality(nodes, [
      { source: "a", target: "b" },
      { source: "c", target: "d" },
    ]);
    expect(q).toEqual({ crossings: 1, nodeHits: 0, nodeOverlaps: 0, score: 1 });
  });

  it("does not count edges that share a node", () => {
    const nodes = [at("a", 0, 0), at("b", 10, 0), at("c", 0, 10)];
    const q = layoutQuality(nodes, [
      { source: "a", target: "b" },
      { source: "a", target: "c" },
    ]);
    expect(q.crossings).toBe(0);
  });

  it("counts an edge passing through a third node", () => {
    // a -> c runs straight through b (the Airline Routes overlap).
    const nodes = [at("a", 0, 0, 2), at("b", 5, 0.5, 2), at("c", 10, 0, 2)];
    const q = layoutQuality(nodes, [{ source: "a", target: "c" }]);
    expect(q.nodeHits).toBe(1);
    expect(q.score).toBe(3);
  });

  it("uses each node's own radius", () => {
    // The edge passes 4 units from b: inside a big circle, clear of a small one.
    const edge = [{ source: "a", target: "c" }];
    const big = layoutQuality([at("a", 0, 0), at("b", 5, 4, 5), at("c", 10, 0)], edge);
    const small = layoutQuality([at("a", 0, 0), at("b", 5, 4, 3), at("c", 10, 0)], edge);
    expect(big.nodeHits).toBe(1);
    expect(small.nodeHits).toBe(0);
  });

  it("counts reverse and parallel edges between one pair once", () => {
    const nodes = [at("a", 0, 0), at("b", 10, 10), at("c", 0, 10), at("d", 10, 0)];
    const edges = [
      { source: "a", target: "b" },
      { source: "b", target: "a" },
      { source: "a", target: "b" },
      { source: "c", target: "d" },
    ];
    expect(layoutQuality(nodes, edges).crossings).toBe(1);
  });

  it("ignores self loops and edges to unknown nodes", () => {
    const nodes = [at("a", 0, 0), at("b", 10, 0)];
    const edges = [
      { source: "a", target: "a" },
      { source: "a", target: "zz" },
      { source: "a", target: "b" },
    ];
    expect(layoutQuality(nodes, edges)).toEqual({ crossings: 0, nodeHits: 0, nodeOverlaps: 0, score: 0 });
  });

  it("counts circles drawn on top of each other", () => {
    const nodes = [at("a", 0, 0, 5), at("b", 8, 0, 5), at("c", 50, 0, 5)];
    const q = layoutQuality(nodes, []);
    expect(q.nodeOverlaps).toBe(1);
    expect(q.score).toBeGreaterThan(0);
  });
});

describe("refinePlacement", () => {
  // A ring a-b-c-d-e with a chord a-c that runs straight through b.
  const ring = [at("a", 0, 0, 20), at("b", 100, 2, 20), at("c", 200, 0, 20), at("d", 200, 200, 20), at("e", 0, 200, 20)];
  const edges = [
    { source: "a", target: "b" },
    { source: "b", target: "c" },
    { source: "c", target: "d" },
    { source: "d", target: "e" },
    { source: "e", target: "a" },
    { source: "a", target: "c" },
  ];

  it("moves a node off an edge that runs through it", () => {
    expect(layoutQuality(ring, edges).nodeHits).toBe(1);

    const refined = refinePlacement(ring, edges, new Set());

    expect(layoutQuality(refined, edges).score).toBe(0);
  });

  it("never moves fixed nodes and never makes the score worse", () => {
    const refined = refinePlacement(ring, edges, new Set(["b"]));

    expect(refined.find((n) => n.id === "b")).toEqual(ring[1]);
    expect(layoutQuality(refined, edges).score).toBeLessThanOrEqual(layoutQuality(ring, edges).score);
  });
});

describe("rotateToFit", () => {
  const column = [at("a", 0, 0, 5), at("b", 0, 100, 5), at("c", 0, 200, 5)];
  const edges = [
    { source: "a", target: "b" },
    { source: "b", target: "c" },
  ];

  it("turns a tall layout sideways for a wide canvas", () => {
    const rotated = rotateToFit(column, 1000, 300);
    const xs = rotated.map((n) => n.x),
      ys = rotated.map((n) => n.y);
    const w = Math.max(...xs) - Math.min(...xs),
      h = Math.max(...ys) - Math.min(...ys);
    expect(w).toBeGreaterThan(3 * h);
  });

  it("keeps distances, so the layout score does not change", () => {
    const square = [at("a", 0, 0, 5), at("b", 100, 10, 5), at("c", 40, 160, 5)];
    const rotated = rotateToFit(square, 1000, 300);
    const d = (p: PlacedNode, q: PlacedNode) => Math.hypot(p.x - q.x, p.y - q.y);
    expect(d(rotated[0], rotated[2])).toBeCloseTo(d(square[0], square[2]), 6);
    expect(layoutQuality(rotated, edges)).toEqual(layoutQuality(square, edges));
  });

  it("leaves a layout alone when it already fits best", () => {
    const row = [at("a", 0, 0, 5), at("b", 100, 0, 5), at("c", 200, 0, 5)];
    expect(rotateToFit(row, 1000, 300)).toEqual(row);
  });
});

describe("compactLayout", () => {
  const spread = [at("a", 0, 0, 20), at("b", 400, 0, 20), at("c", 200, 300, 20)];
  const edges = [
    { source: "a", target: "b" },
    { source: "b", target: "c" },
  ];
  const gap = (p: PlacedNode, q: PlacedNode) => Math.hypot(p.x - q.x, p.y - q.y) - p.r - q.r;

  it("pulls a spread-out layout together", () => {
    const compacted = compactLayout(spread, edges, 30);
    expect(gap(compacted[0], compacted[1])).toBeLessThan(gap(spread[0], spread[1]) * 0.6);
  });

  it("keeps joined nodes far enough apart to show the edge", () => {
    const compacted = compactLayout(spread, edges, 30);
    expect(gap(compacted[0], compacted[1])).toBeGreaterThanOrEqual(30 - 1e-6);
    expect(gap(compacted[1], compacted[2])).toBeGreaterThanOrEqual(30 - 1e-6);
  });

  it("pulls a very spread-out layout in below a fifth of its size when that still fits", () => {
    const far = [at("a", 0, 0, 5), at("b", 1000, 0, 5)];
    const compacted = compactLayout(far, [{ source: "a", target: "b" }], 10);
    const g = gap(compacted[0], compacted[1]);
    expect(g).toBeGreaterThanOrEqual(10 - 1e-6);
    expect(g).toBeLessThan(20);
  });

  it("never makes the score worse", () => {
    // b sits just off the a-c edge: pulling in would run the edge through it.
    const tight = [at("a", 0, 0, 10), at("b", 100, 40, 10), at("c", 200, 0, 10)];
    const chord = [{ source: "a", target: "c" }];
    const compacted = compactLayout(tight, chord, 30);
    expect(layoutQuality(compacted, chord).score).toBeLessThanOrEqual(layoutQuality(tight, chord).score);
  });
});

describe("bloomSeeds", () => {
  const origin = { x: 0, y: 0 };
  const angleOf = (p: { x: number; y: number }) => Math.atan2(p.y, p.x);

  it("spreads new nodes around a node without neighbours", () => {
    const seeds = bloomSeeds(origin, [], 4, 100);
    expect(seeds).toHaveLength(4);
    for (const p of seeds) expect(Math.hypot(p.x, p.y)).toBeCloseTo(100);
  });

  it("places them in the widest gap between the existing neighbours", () => {
    // Neighbours to the east and north-east: the open side is west.
    const seeds = bloomSeeds(origin, [0, Math.PI / 4], 3, 100);
    for (const p of seeds) {
      const a = angleOf(p);
      expect(Math.abs(a) > Math.PI / 4 + 0.1).toBe(true);
    }
    expect(seeds.some((p) => p.x < 0)).toBe(true);
  });
});

describe("rotateToFit gain threshold", () => {
  it("leaves a layout alone when turning gains less than asked", () => {
    // A slightly tall square-ish layout in a square view: turning gains little.
    const nodes = [at("a", 0, 0, 5), at("b", 100, 0, 5), at("c", 0, 110, 5), at("d", 100, 110, 5)];
    expect(rotateToFit(nodes, 500, 500, 1.1)).toBe(nodes);
  });
});
