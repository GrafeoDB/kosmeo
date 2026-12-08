/** A node as the path search reads it: only its id. */
export interface PathNode {
  id: string;
}

/** An edge as the path search reads it: both ends by node id. */
export interface PathEdge {
  source: string;
  target: string;
}

export interface PathOptions {
  /** Follow edges from source to target only. Default false: a hop is a hop in a graph view. */
  directed?: boolean;
}

/**
 * - `connected`: every leg has a path in the loaded graph.
 * - `not-connected-in-loaded-graph`: some leg has none in the nodes and edges the view holds.
 * - `not-connected`: none in the whole database. Never returned by {@link findPath}: only the app, asking the database,
 *   can say so.
 */
export type PathStatus = "connected" | "not-connected-in-loaded-graph" | "not-connected";

/**
 * The shortest path between two consecutive selected nodes; `hops` and `path` are null and empty when there is none.
 * {@link findPath} sets `status` to `connected` or `not-connected-in-loaded-graph`; the view sets `not-connected` from
 * the app's answer.
 */
export interface PathLeg {
  status: PathStatus;
  from: string;
  to: string;
  hops: number | null;
  /** The node ids from `from` to `to`, both included. */
  path: string[];
}

export interface PathResult {
  /** What its legs add up to: see {@link pathStatus}. */
  status: PathStatus;
  /** The sum of the legs' hops; null unless connected. */
  hops: number | null;
  /** The walk through every selected node in selection order, each leg after the one before; empty unless connected. */
  path: string[];
  legs: PathLeg[];
}

/**
 * Hop distance and shortest path between selected nodes, by breadth-first search over the loaded graph. With more than
 * two selected, the path goes through them in selection order, one leg per consecutive pair. Null below two selected.
 */
export function findPath(
  graph: { nodes: readonly PathNode[]; edges: readonly PathEdge[] },
  selected: readonly string[],
  { directed = false }: PathOptions = {},
): PathResult | null {
  if (selected.length < 2) return null;
  const next = new Map<string, string[]>(graph.nodes.map((node) => [node.id, []]));
  for (const { source, target } of graph.edges) {
    if (source === target) continue;
    next.get(source)?.push(target);
    if (!directed) next.get(target)?.push(source);
  }
  const legs = selected.slice(1).map((to, i) => leg(next, selected[i], to));
  const status = pathStatus(legs);
  if (status !== "connected") return { status, hops: null, path: [], legs };
  return {
    status,
    hops: legs.reduce((sum, one) => sum + (one.hops ?? 0), 0),
    path: [legs[0].path[0], ...legs.flatMap((one) => one.path.slice(1))],
    legs,
  };
}

/**
 * A path's status from its legs': `not-connected` if any leg is (the app's answer), else
 * `not-connected-in-loaded-graph` if any leg is, else `connected`. The view recomputes it after setting a leg from the
 * app's answer.
 */
export function pathStatus(legs: readonly PathLeg[]): PathStatus {
  const statuses = new Set(legs.map((one) => one.status));
  if (statuses.has("not-connected")) return "not-connected";
  return statuses.has("not-connected-in-loaded-graph") ? "not-connected-in-loaded-graph" : "connected";
}

function leg(next: Map<string, string[]>, from: string, to: string): PathLeg {
  const none: PathLeg = { status: "not-connected-in-loaded-graph", from, to, hops: null, path: [] };
  if (!next.has(from) || !next.has(to)) return none;
  const parent = new Map<string, string | null>([[from, null]]);
  const queue = [from];
  for (let i = 0; i < queue.length && !parent.has(to); i++) {
    for (const neighbour of next.get(queue[i]) ?? []) {
      if (parent.has(neighbour)) continue;
      parent.set(neighbour, queue[i]);
      queue.push(neighbour);
    }
  }
  if (!parent.has(to)) return none;
  const path = [to];
  for (let at = parent.get(to); at != null; at = parent.get(at)) path.push(at);
  path.reverse();
  return { status: "connected", from, to, hops: path.length - 1, path };
}

/** What a view asks the app through `onFindPath`: the full shortest path through the selected nodes, leg by leg. */
export interface FindPathRequest {
  /** The selected node ids in selection order, 2 or more; leg i runs from ids[i] to ids[i + 1]. */
  ids: string[];
  /** The view's `directed`: true follows relationships from source to target only. */
  directed: boolean;
  /** Aborted when the selection changes, the graph drops one of `ids`, or the view unmounts. */
  signal: AbortSignal;
}

/**
 * The app's answer, one entry per leg: the leg's nodes and edges, already merged into the graph the app passes the
 * view (`mergeGraph`), or null where the ends are not connected at all.
 */
export interface FindPathAnswer {
  legs: ({ nodes: { id: string }[]; edges: { source: string; target: string }[] } | null)[];
}

/**
 * The edges a path runs along, by id: every edge between two consecutive nodes of it, parallel ones too, either way
 * round unless `directed`. Self-loops are never on a path.
 */
export function pathEdges(edges: readonly { id: string; source: string; target: string }[], path: readonly string[], directed = false): string[] {
  const step = (from: string, to: string) => `${from}\u0000${to}`;
  const steps = new Set(path.slice(1).map((to, i) => step(path[i], to)));
  const on = ({ source, target }: { source: string; target: string }) =>
    source !== target && (steps.has(step(source, target)) || (!directed && steps.has(step(target, source))));
  return edges.filter(on).map((edge) => edge.id);
}

/** `result` with the legs the database marked not connected at all (`none[i]` true) set so, and its status, hops and path after them. */
export function withAnswer(result: PathResult, none: readonly boolean[]): PathResult {
  if (!none.some(Boolean)) return result;
  const legs = result.legs.map((one, i): PathLeg => (none[i] ? { ...one, status: "not-connected", hops: null, path: [] } : one));
  return { status: pathStatus(legs), hops: null, path: [], legs };
}
