import { describe, expect, it } from "vitest";
import { buildGraph, graphData, GraphStage, GraphView, GraphView3D, layoutPositions, type GraphNode } from "../../src/index.js";

// A plain graph, as an app without labels, types or properties has it
const nodes = [{ id: "a" }, { id: "b" }, { id: "c" }];
const edges = [
  { source: "a", target: "b" },
  { source: "b", target: "c" },
  { source: "b", target: "c" },
];

describe("a plain graph", () => {
  it("is what the views and layoutPositions take: ids for nodes, ends for edges", () => {
    // Compiles, or the typecheck fails: the minimal shape is each view's and layoutPositions' input
    const views = [
      <GraphView key="2d" nodes={nodes} edges={edges} />,
      <GraphView3D key="3d" nodes={nodes} edges={edges} />,
      <GraphStage key="stage" nodes={nodes} edges={edges} />,
    ];
    expect(views).toHaveLength(3);
    expect(typeof layoutPositions).toBe("function");
    const positions: (graph: { nodes: { id: string }[]; edges: { source: string; target: string }[] }) => unknown = layoutPositions;
    expect(positions).toBe(layoutPositions);
  });

  it("gets no labels, no properties, no type, and edge ids from their ends and place, parallel edges apart", () => {
    const graph = graphData(nodes, edges);
    expect(graph.nodes[0]).toEqual({ id: "a", labels: [], properties: {} });
    expect(graph.edges.map((edge) => edge.id)).toEqual(["a->b#0", "b->c#1", "b->c#2"]);
    expect(graph.edges[0]).toEqual({ id: "a->b#0", source: "a", target: "b", type: "", properties: {} });
  });

  it("keeps a node or edge that has every field as the same object, and a given id", () => {
    const full: GraphNode = { id: "a", labels: ["Person"], properties: { name: "Ada" } };
    const edge = { id: "own", type: "KNOWS", source: "a", target: "a", properties: {} };
    const graph = graphData([full], [edge, { id: "mine", source: "a", target: "a" }]);
    expect(graph.nodes[0]).toBe(full);
    expect(graph.edges[0]).toBe(edge);
    expect(graph.edges[1].id).toBe("mine");
  });

  it("draws: every node in the default category, captioned by its id, every edge kept", () => {
    const graph = buildGraph(graphData(nodes, edges));
    expect(graph.order).toBe(3);
    expect(graph.size).toBe(3);
    expect(graph.getNodeAttribute("b", "label")).toBe("b");
    expect(graph.getNodeAttribute("b", "category")).toBeNull();
  });
});
