import { describe, expect, it } from "vitest";
import { fromGraphology } from "../../src/graphology.ts";

type Attributes = Record<string, unknown>;

// What kosmeo/graphology reads of a graphology graph, in insertion order
const graph = (nodes: [string, Attributes][], edges: [string, string, string, Attributes][]) => ({
  order: nodes.length,
  forEachNode: (callback: (node: string, attributes: Attributes) => void) => {
    for (const [node, attributes] of nodes) callback(node, attributes);
  },
  forEachEdge: (callback: (edge: string, attributes: Attributes, source: string, target: string) => void) => {
    for (const [edge, source, target, attributes] of edges) callback(edge, attributes, source, target);
  },
});

const triangle = graph(
  [
    ["a", { label: "Alice", kind: "person", size: 3, x: 1, y: 2 }],
    ["b", { label: "Bob", kind: "person", size: 1 }],
    ["c", { label: "Acme", kind: ["company", "customer"], size: 2 }],
  ],
  [
    ["e1", "a", "b", { rel: "KNOWS", since: 2020 }],
    ["e2", "b", "c", { rel: "WORKS_AT" }],
    ["e3", "a", "c", { rel: "WORKS_AT" }],
  ],
);

describe("fromGraphology", () => {
  it("gives the nodes the views take: ids, properties and a position where x and y are finite numbers", () => {
    const { nodes } = fromGraphology(triangle);
    expect(nodes).toEqual([
      {
        id: "a",
        labels: [],
        properties: { label: "Alice", kind: "person", size: 3, x: 1, y: 2 },
        position: { x: 1, y: 2 },
      },
      { id: "b", labels: [], properties: { label: "Bob", kind: "person", size: 1 } },
      { id: "c", labels: [], properties: { label: "Acme", kind: ["company", "customer"], size: 2 } },
    ]);
  });

  it("gives no position where x or y is not finite", () => {
    const { nodes } = fromGraphology(
      graph(
        [
          ["a", { x: Number.NaN, y: 1 }],
          ["b", { x: 1, y: Infinity }],
        ],
        [],
      ),
    );
    expect(nodes.map((node) => node.position)).toEqual([undefined, undefined]);
  });

  it("reads the labels from the category attribute, one or a list", () => {
    const { nodes } = fromGraphology(triangle, { category: "kind" });
    expect(nodes.map((node) => node.labels)).toEqual([["person"], ["person"], ["company", "customer"]]);
  });

  it("gives the edges the views take, typed from the edgeType attribute", () => {
    const { edges } = fromGraphology(triangle, { edgeType: "rel" });
    expect(edges[0]).toEqual({
      id: "e1",
      type: "KNOWS",
      source: "a",
      target: "b",
      properties: { rel: "KNOWS", since: 2020 },
    });
    expect(fromGraphology(triangle).edges.map((edge) => edge.type)).toEqual(["", "", ""]);
  });

  it("copies each attribute map, so the views can't set or delete the graph's attributes; the values are shared", () => {
    const { nodes } = fromGraphology(triangle);
    nodes[0].properties.label = "changed";
    delete nodes[1].properties.kind;
    expect(fromGraphology(triangle).nodes[0].properties.label).toBe("Alice");
    expect(fromGraphology(triangle).nodes[1].properties.kind).toBe("person");
    expect(fromGraphology(triangle).nodes[2].properties.kind).toBe(nodes[2].properties.kind);
  });

  it("gives the engine's arrays from kosmeo/graphology, in the same order", () => {
    const { nodes, layout } = fromGraphology(triangle, { size: "size", edgeType: "rel" });
    expect(layout.ids).toEqual(nodes.map((node) => node.id));
    expect(layout.nodeCount).toBe(3);
    expect([...layout.edges]).toEqual([0, 1, 1, 2, 0, 2]);
    expect([...(layout.size ?? [])]).toEqual([3, 1, 2]);
    expect(layout.types).toEqual(["KNOWS", "WORKS_AT"]);
  });

  it("passes kosmeo/graphology's refusal on", () => {
    expect(() => fromGraphology(triangle, { weight: "since" })).toThrow(/e2/);
  });
});
