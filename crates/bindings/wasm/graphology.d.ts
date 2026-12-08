/** A graphology graph as `kosmeo/graphology` reads it; any object with these methods will do. */
export interface GraphologyReadable {
  order: number;
  forEachNode(callback: (node: string, attributes: Record<string, unknown>) => void): void;
  forEachEdge(callback: (edge: string, attributes: Record<string, unknown>, source: string, target: string) => void): void;
}

/** A graphology graph as `assignPositions` writes to it. */
export interface GraphologyWritable {
  setNodeAttribute(node: string, name: string, value: unknown): unknown;
}

/** The engine's input for a graph; `size`, `edgeWeights`, `edgeType` and `types` go to Options under these names. */
export interface GraphologyInput {
  /** Node ids in graphology's order: node `i` of the layout is `ids[i]`. */
  ids: string[];
  nodeCount: number;
  /** Edges as index pairs, self-loops and parallel edges kept. */
  edges: Uint32Array;
  size?: Float32Array;
  edgeWeights?: Float32Array;
  /** Per edge, an index into `types`. */
  edgeType?: Uint32Array;
  /** The edge types' names, in order of first appearance. */
  types?: string[];
}

/**
 * The engine's input for `graph` (directed, undirected, mixed or multi). `size` and `weight` name number attributes,
 * `edgeType` an attribute whose values become edge types; every node or edge must have a named one. Throws a
 * KosmeoError with code "InvalidOption" naming the first node or edge without (or with a non-finite number), and a
 * TypeError when `graph` lacks a method it needs.
 */
export function fromGraphology(
  graph: GraphologyReadable,
  attributes?: { size?: string; weight?: string; edgeType?: string },
): GraphologyInput;

/**
 * Writes `positions` (the engine's flat x, y or x, y, z per node, in `ids` order) to `graph` as the node attributes
 * `x`, `y` and, in 3D, `z`. `dimensions` defaults to 2. Throws a RangeError when the length doesn't match.
 */
export function assignPositions(
  graph: GraphologyWritable,
  ids: readonly string[],
  positions: ArrayLike<number>,
  options?: { dimensions?: 2 | 3 },
): void;
