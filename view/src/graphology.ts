import { fromGraphology as layoutInput, type GraphologyInput } from "kosmeo/graphology";

type Attributes = Record<string, unknown>;

/** A graphology graph as {@link fromGraphology} reads it; any object with these methods will do. */
export interface GraphologyGraph {
  order: number;
  forEachNode(callback: (node: string, attributes: Attributes) => void): void;
  forEachEdge(callback: (edge: string, attributes: Attributes, source: string, target: string) => void): void;
}

export interface FromGraphologyOptions {
  /** The node attribute whose value (a string or a list) becomes the node's labels, which the views colour by. */
  category?: string;
  /** The edge attribute whose value becomes the edge's type, for the views and the engine's `edgeType`. */
  edgeType?: string;
  /** The node attribute the engine reads as each node's size (kosmeo/graphology's `size`). */
  size?: string;
  /** The edge attribute the engine reads as each edge's weight (kosmeo/graphology's `weight`). */
  weight?: string;
}

/**
 * A graphology graph as the views take it: `nodes` and `edges` (ids, labels, a copy of each attribute map as
 * properties, its values shared with the graph, and a node's finite `x` and `y` as its position), and `layout`, the engine's arrays from kosmeo/graphology in the same order. Throws
 * what kosmeo/graphology throws for a node or edge without a named number attribute.
 */
export function fromGraphology(graph: GraphologyGraph, options: FromGraphologyOptions = {}) {
  const { category, edgeType, size, weight } = options;
  const layout: GraphologyInput = layoutInput(graph, { size, weight, edgeType });
  const nodes: {
    id: string;
    labels: string[];
    properties: Attributes;
    position?: { x: number; y: number };
  }[] = [];
  graph.forEachNode((id, attributes) => {
    const value = category === undefined ? undefined : attributes[category];
    const labels = value == null ? [] : Array.isArray(value) ? value.map(String) : [String(value)];
    const { x, y } = attributes;
    nodes.push({
      id,
      labels,
      properties: { ...attributes },
      ...(typeof x === "number" && typeof y === "number" && Number.isFinite(x) && Number.isFinite(y) ? { position: { x, y } } : {}),
    });
  });
  const edges: { id: string; type: string; source: string; target: string; properties: Attributes }[] = [];
  graph.forEachEdge((id, attributes, source, target) => {
    const type = edgeType === undefined ? undefined : attributes[edgeType];
    edges.push({ id, type: type == null ? "" : String(type), source, target, properties: { ...attributes } });
  });
  return { nodes, edges, layout };
}
