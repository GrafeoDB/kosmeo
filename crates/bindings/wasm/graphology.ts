// `kosmeo/graphology`: a graphology graph in, the engine's arrays out, and positions written back, as Python's
// `kosmeo.networkx`. No dependency and no engine import, so it works beside every entry; the package ships it as
// graphology.js, this file with its types stripped, beside graphology.d.ts. Duck-typed: any object with the graphology
// methods it uses will do.
type Attributes = Record<string, unknown>;

interface Readable {
  order: number;
  forEachNode(callback: (node: string, attributes: Attributes) => void): void;
  forEachEdge(callback: (edge: string, attributes: Attributes, source: string, target: string) => void): void;
}

interface Writable {
  setNodeAttribute(node: string, name: string, value: unknown): unknown;
}

export interface GraphologyInput {
  ids: string[];
  nodeCount: number;
  edges: Uint32Array;
  size?: Float32Array;
  edgeWeights?: Float32Array;
  edgeType?: Uint32Array;
  types?: string[];
}

function lacking(graph: unknown, methods: string[]): void {
  const missing = methods.filter((m) => graph == null || !(m in (graph as object)));
  if (missing.length) throw new TypeError(`not a graphology graph: it has no ${missing.join(", ")}`);
}

// The engine's own error shape, so one guard catches both
function refused(message: string, option: string): Error {
  return Object.assign(new Error(message), { name: "KosmeoError", code: "InvalidOption", detail: { option } });
}

function finite(value: unknown, what: string, attribute: string, option: string): number {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    const found = value === undefined ? `has no "${attribute}"` : `has "${attribute}" ${String(value)}, not a finite number`;
    throw refused(`${what} ${found}; give every one a finite number, or leave \`${option}\` out`, option);
  }
  return value;
}

/**
 * The engine's input for `graph`: node ids in graphology's order, edges as index pairs (self-loops and parallel
 * edges kept), and, for each attribute named, its arrays under the Options names they go to. `size` and `weight`
 * name number attributes, `edgeType` an attribute whose values become edge types (numbered in order of first
 * appearance, named in `types`); every node or edge must have a named one, or it throws, naming the first without.
 */
export function fromGraphology(
  graph: Readable,
  attributes: { size?: string; weight?: string; edgeType?: string } = {},
): GraphologyInput {
  lacking(graph, ["order", "forEachNode", "forEachEdge"]);
  const { size, weight, edgeType } = attributes;
  const ids: string[] = [];
  const index = new Map<string, number>();
  const sizes: number[] = [];
  graph.forEachNode((node, a) => {
    index.set(node, ids.length);
    ids.push(node);
    if (size !== undefined) sizes.push(finite(a[size], `node ${node}`, size, "size"));
  });
  const edges: number[] = [];
  const weights: number[] = [];
  const kinds: number[] = [];
  const types = new Map<string, number>();
  graph.forEachEdge((edge, a, source, target) => {
    edges.push(index.get(source)!, index.get(target)!);
    if (weight !== undefined) weights.push(finite(a[weight], `edge ${edge}`, weight, "weight"));
    if (edgeType !== undefined) {
      const value = a[edgeType];
      if (value === undefined || value === null) {
        throw refused(`edge ${edge} has no "${edgeType}"; give every edge one, or leave \`edgeType\` out`, "edgeType");
      }
      const name = String(value);
      if (!types.has(name)) types.set(name, types.size);
      kinds.push(types.get(name)!);
    }
  });
  const input: GraphologyInput = { ids, nodeCount: ids.length, edges: Uint32Array.from(edges) };
  if (size !== undefined) input.size = Float32Array.from(sizes);
  if (weight !== undefined) input.edgeWeights = Float32Array.from(weights);
  if (edgeType !== undefined) {
    input.edgeType = Uint32Array.from(kinds);
    input.types = [...types.keys()];
  }
  return input;
}

/**
 * Writes `positions` (the engine's flat x, y or x, y, z per node, in `ids` order) to `graph` as the node attributes
 * `x`, `y` and, in 3D, `z`. `dimensions` defaults to 2.
 */
export function assignPositions(
  graph: Writable,
  ids: readonly string[],
  positions: ArrayLike<number>,
  options: { dimensions?: 2 | 3 } = {},
): void {
  lacking(graph, ["setNodeAttribute"]);
  const dimensions = options.dimensions ?? 2;
  if (dimensions !== 2 && dimensions !== 3) throw new RangeError(`dimensions is ${dimensions}; 2 or 3`);
  if (positions.length !== ids.length * dimensions) {
    throw new RangeError(`${positions.length} positions for ${ids.length} nodes in ${dimensions}D; expected ${ids.length * dimensions}`);
  }
  const axes = dimensions === 3 ? ["x", "y", "z"] : ["x", "y"];
  ids.forEach((id, i) => axes.forEach((axis, k) => graph.setNodeAttribute(id, axis, positions[i * dimensions + k])));
}
