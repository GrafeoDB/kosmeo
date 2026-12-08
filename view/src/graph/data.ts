/** A node as the views take it: an id, its labels and properties, and an optional position for a node new in an update. */
export interface GraphNode {
  id: string;
  labels: string[];
  properties: Record<string, unknown>;
  /** Where the graph view puts this node, in graph coordinates, when it is new in an update shown without a layout. */
  position?: { x: number; y: number };
}

/** A relationship as the views take it: an id, its type, both ends by node id, and its properties. */
export interface GraphEdge {
  id: string;
  type: string;
  source: string;
  target: string;
  properties: Record<string, unknown>;
}

/** The nodes and edges of one graph; a query result fits as it is. */
export interface GraphData {
  nodes: GraphNode[];
  edges: GraphEdge[];
}

/** A node as an app may give it: an id at least. Labels put it in a category (none: the default one); its properties hold its caption (`name`, `title` or `label`) and what its card lists. */
export interface NodeInput {
  id: string;
  labels?: string[];
  properties?: Record<string, unknown>;
  position?: { x: number; y: number };
}

/**
 * A relationship as an app may give it: its two ends at least. Without an id it gets one from its ends and its place
 * in the list, which changes when the app reorders its edges: give `id` when edges carry a selection or other state.
 */
export interface EdgeInput {
  source: string;
  target: string;
  id?: string;
  type?: string;
  properties?: Record<string, unknown>;
}

/** The nodes and edges of one graph as an app may give them. */
export interface GraphInput {
  nodes: NodeInput[];
  edges: EdgeInput[];
}

/**
 * The graph as the views take it, with each missing field filled: no labels, no properties, no type, and an edge id
 * `<source>-><target>#<index>`. A node or edge that has every field is kept as the same object.
 */
export function graphData(nodes: readonly NodeInput[], edges: readonly EdgeInput[]): GraphData {
  return {
    nodes: nodes.map((node) =>
      node.labels && node.properties ? (node as GraphNode) : { ...node, labels: node.labels ?? [], properties: node.properties ?? {} },
    ),
    edges: edges.map((edge, index) =>
      edge.id !== undefined && edge.type !== undefined && edge.properties
        ? (edge as GraphEdge)
        : { ...edge, id: edge.id ?? `${edge.source}->${edge.target}#${index}`, type: edge.type ?? "", properties: edge.properties ?? {} },
    ),
  };
}

/**
 * `data` with what `additions` has and it lacks, by id, keeping `data`'s order and objects; `data` itself when nothing
 * is new. For merging a path the database found, or an expansion. An edge without an id is told apart by its ends and
 * type.
 */
export function mergeGraph<T extends GraphInput>(data: T, additions: GraphInput): T {
  const edgeKey = (edge: EdgeInput) => edge.id ?? `${edge.source}->${edge.target}:${edge.type ?? ""}`;
  // True the first time a key comes, in data or in additions
  const firstIn = (seen: Set<string>) => (key: string) => !seen.has(key) && seen.add(key).has(key);
  const newNode = firstIn(new Set(data.nodes.map((node) => node.id)));
  const newEdge = firstIn(new Set(data.edges.map(edgeKey)));
  const nodes = additions.nodes.filter((node) => newNode(node.id));
  const edges = additions.edges.filter((edge) => newEdge(edgeKey(edge)));
  return nodes.length === 0 && edges.length === 0 ? data : { ...data, nodes: [...data.nodes, ...nodes], edges: [...data.edges, ...edges] };
}
