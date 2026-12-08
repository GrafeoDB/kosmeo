import { MultiDirectedGraph } from "graphology";
import type { Attributes } from "graphology-types";
import { describe, expect, it } from "vitest";
import { circularLayout, placeFrom, randomLayout, seedAround } from "../../src/graph/layouts.js";
import { buildGraph } from "../../src/graph/model.js";
import type { GraphData, GraphNode } from "../../src/graph/data.js";

const node = (id: string, extra: Partial<GraphNode> = {}): GraphNode => ({ id, labels: ["Person"], properties: {}, ...extra });

function result(ids: string[], edges: [string, string][] = [], extra: Record<string, Partial<GraphNode>> = {}): GraphData {
  return {
    nodes: ids.map((id) => node(id, extra[id])),
    edges: edges.map(([source, target], i) => ({ id: `e${i}`, type: "KNOWS", source, target, properties: {} })),
  };
}

function graphOf(count: number): MultiDirectedGraph {
  return buildGraph(result(Array.from({ length: count }, (_, i) => `n${i}`)));
}

const positions = (graph: MultiDirectedGraph) => new Map(graph.mapNodes((id, { x, y }) => [id, { x, y }] as const));
const distance = (a: Attributes, b: Attributes) => Math.hypot(a.x - b.x, a.y - b.y);

describe("circularLayout", () => {
  it("places n nodes at equal angles on one circle", () => {
    const graph = graphOf(7);
    circularLayout(graph);
    const points = [...positions(graph).values()];
    const radius = distance(points[0], { x: 0, y: 0 });
    expect(radius).toBeGreaterThan(0);
    const angles = points.map((p) => {
      expect(distance(p, { x: 0, y: 0 })).toBeCloseTo(radius, 6);
      return (Math.atan2(p.y, p.x) + 2 * Math.PI) % (2 * Math.PI);
    });
    angles.sort((a, b) => a - b);
    for (let i = 1; i < angles.length; i++) expect(angles[i] - angles[i - 1]).toBeCloseTo((2 * Math.PI) / 7, 6);
  });
});

describe("randomLayout", () => {
  it("is deterministic for a given seed", () => {
    const a = graphOf(20);
    const b = graphOf(20);
    const c = graphOf(20);
    randomLayout(a, 7);
    randomLayout(b, 7);
    randomLayout(c, 8);
    expect(positions(a)).toEqual(positions(b));
    expect(positions(a)).not.toEqual(positions(c));
  });
});

describe("seedAround", () => {
  const anchor = { x: 40, y: -10, size: 9 };
  const spread = (count: number) => {
    const ids = Array.from({ length: count }, (_, i) => `new${i}`);
    const seeds = seedAround(anchor, ids);
    expect([...seeds.keys()]).toEqual(ids);
    return [...seeds.values()];
  };
  // Two rings (4 and 6.5 times the size) hold 23
  for (const count of [1, 12, 23]) {
    it(`puts ${count} new nodes within 8 times the anchor's size of it, and at least 4 times`, () => {
      for (const p of spread(count)) {
        expect(distance(p, anchor)).toBeLessThanOrEqual(8 * anchor.size);
        expect(distance(p, anchor)).toBeGreaterThanOrEqual(4 * anchor.size - 1e-9);
      }
    });
  }
  it("keeps 100 new nodes at least 2.5 times the anchor's size apart, within and across rings", () => {
    const points = spread(100);
    for (const [i, p] of points.entries()) {
      for (const q of points.slice(i + 1)) expect(distance(p, q)).toBeGreaterThanOrEqual(2.5 * anchor.size - 1e-9);
    }
  });
});

describe("placeFrom", () => {
  function shown(): MultiDirectedGraph {
    const previous = buildGraph(
      result(
        ["a", "b", "c"],
        [
          ["a", "b"],
          ["b", "c"],
        ],
      ),
    );
    previous.mergeNodeAttributes("a", { x: 100, y: 0 });
    previous.mergeNodeAttributes("b", { x: 0, y: 0 });
    previous.mergeNodeAttributes("c", { x: -100, y: 20 });
    return previous;
  }

  it("moves the nodes shown before to where they were and returns them", () => {
    const next = result(
      ["a", "b", "c", "d"],
      [
        ["a", "b"],
        ["b", "c"],
        ["d", "a"],
      ],
    );
    const graph = buildGraph(next);
    const kept = placeFrom(graph, shown(), next, { anchorId: "a" });
    expect(kept).toEqual(positions(shown()));
    for (const [id, at] of positions(shown())) expect(positions(graph).get(id)).toEqual(at);
  });

  it("seeds the new nodes around the anchor", () => {
    const next = result(
      ["a", "b", "c", "d", "e"],
      [
        ["a", "b"],
        ["b", "c"],
        ["d", "a"],
        ["e", "a"],
      ],
    );
    const graph = buildGraph(next);
    placeFrom(graph, shown(), next, { anchorId: "a" });
    const a = graph.getNodeAttributes("a");
    for (const id of ["d", "e"]) expect(distance(graph.getNodeAttributes(id), a)).toBeLessThanOrEqual(8 * a.size);
    expect(distance(graph.getNodeAttributes("d"), graph.getNodeAttributes("e"))).toBeGreaterThanOrEqual(2 * a.size);
  });

  it("without a layout, puts a new node at its position hint", () => {
    const next = result(["a", "b", "c", "d"], [["d", "a"]], { d: { position: { x: 7, y: 8 } } });
    const graph = buildGraph(next);
    placeFrom(graph, shown(), next, { still: true });
    expect(positions(graph).get("d")).toEqual({ x: 7, y: 8 });
  });

  it("without a layout, puts a new node next to its first placed neighbour, clear of the others", () => {
    const next = result(
      ["a", "b", "c", "d"],
      [
        ["a", "b"],
        ["b", "c"],
        ["d", "b"],
      ],
    );
    const graph = buildGraph(next);
    placeFrom(graph, shown(), next, { still: true });
    const d = graph.getNodeAttributes("d");
    const b = graph.getNodeAttributes("b");
    expect(distance(d, b)).toBeLessThanOrEqual(8 * b.size);
    for (const id of ["a", "b", "c"]) expect(distance(d, graph.getNodeAttributes(id))).toBeGreaterThanOrEqual(2 * b.size);
  });

  it("without a layout, spreads new nodes with no hint and no placed neighbour around the middle, apart", () => {
    const next = result(
      ["a", "b", "c", "x", "y", "z"],
      [
        ["a", "b"],
        ["b", "c"],
      ],
    );
    const graph = buildGraph(next);
    placeFrom(graph, shown(), next, { still: true });
    const spots = ["x", "y", "z"].map((id) => graph.getNodeAttributes(id));
    const size = spots[0].size;
    for (let i = 0; i < spots.length; i++) {
      for (let j = i + 1; j < spots.length; j++) expect(distance(spots[i], spots[j])).toBeGreaterThanOrEqual(2 * size);
    }
  });

  it("keeps nothing when no node was shown before", () => {
    const next = result(["x", "y"], [["x", "y"]]);
    const graph = buildGraph(next);
    const before = positions(graph);
    expect(placeFrom(graph, shown(), next, { anchorId: "x" }).size).toBe(0);
    expect(positions(graph)).toEqual(before);
  });
});
