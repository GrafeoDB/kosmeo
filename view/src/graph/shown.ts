import type { GraphEdge, GraphNode } from "./data.js";

/** Which nodes and edges GraphView's `shown` keeps in: result ids, or a test on each. Missing keeps every one. */
export interface GraphShown {
  nodes?: ReadonlySet<string> | ((node: GraphNode) => boolean);
  edges?: ReadonlySet<string> | ((edge: GraphEdge) => boolean);
  /** What becomes of the rest: "fade" (default) or "hide". */
  outside?: "fade" | "hide";
}

const passes = <T extends { id: string }>(test: ReadonlySet<string> | ((item: T) => boolean) | undefined, item: T) =>
  test === undefined || (typeof test === "function" ? test(item) : test.has(item.id));

/** The ids `shown` leaves out, in result order: an edge is out when either end is out, or when it fails `edges`. */
export function leftOut(nodes: readonly GraphNode[], edges: readonly GraphEdge[], shown: GraphShown): { nodes: string[]; edges: string[] } {
  const out = first(nodes)
    .filter((n) => !passes(shown.nodes, n))
    .map((n) => n.id);
  const left = new Set(out);
  // buildGraph skips an edge with an end it doesn't have, so a repeated id keeps its first row with both ends
  const ids = new Set(nodes.map((n) => n.id));
  return {
    nodes: out,
    edges: first(edges.filter((e) => ids.has(e.source) && ids.has(e.target)))
      .filter((e) => left.has(e.source) || left.has(e.target) || !passes(shown.edges, e))
      .map((e) => e.id),
  };
}

/** Each id's first row: the one buildGraph keeps when a result repeats an id. */
function first<T extends { id: string }>(items: readonly T[]): T[] {
  const seen = new Set<string>();
  return items.filter((item) => !seen.has(item.id) && Boolean(seen.add(item.id)));
}
