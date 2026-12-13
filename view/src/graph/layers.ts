// The 2.5D view: a node or relationship type hidden on a lower layer, drawn faint under the rest, with the paths
// through its nodes kept as thin, light derived relationships. kosmeo chooses the layers (its `hide` option); this module
// writes them into the graph model, where the renderer, the gestures and the fit read them.
import type { MultiDirectedGraph } from "graphology";

/** A type kosmeo weighed for the lower layer: what hiding it takes out (its nodes plus relationships, as a share of the
 * graph's), and the nodes it would hide. */
export interface HideCandidate {
  kind: "node" | "edge";
  type: string;
  score: number;
  hiddenNodes: number;
  /** False where hiding it would leave the top layer empty: auto never picks it, an explicit pick still may. */
  eligible?: boolean;
}

/** Which type kosmeo hid, why, and the other types it weighed. */
export interface HiddenChoice {
  kind: "node" | "edge";
  type: string;
  /** What hiding it takes out: its nodes plus relationships, as a share of the graph's. */
  score: number;
  candidates: HideCandidate[];
}

/** The 2.5D view's choice: the types kosmeo puts on a lower layer, one or a list of each kind, or kosmeo's own pick ("auto"). */
export type HideChoice = "auto" | { node?: string | string[]; edge?: string | string[] };

/** A type on a lower layer. */
export interface HiddenType {
  kind: "node" | "edge";
  type: string;
}

/** Every type a run hid, node types first. */
export const hiddenTypesOf = (data: LayerData | null): HiddenType[] =>
  (data?.hiddenTypes ?? (data?.hidden ? [data.hidden] : [])).map(({ kind, type }) => ({ kind, type }));

/** What a view reports to `onHideResult`. */
export function hideResult(data: LayerData | null): { hidden: HiddenType | null; hiddenTypes: HiddenType[] } {
  const hiddenTypes = hiddenTypesOf(data);
  return { hidden: hiddenTypes[0] ?? null, hiddenTypes };
}

/** The types a choice names, node types first; "auto" names none. */
export function typesOf(hide: HideChoice | null): HiddenType[] {
  if (hide === null || hide === "auto") return [];
  const of = (kind: "node" | "edge") => [hide[kind] ?? []].flat().map((type) => ({ kind, type }));
  return [...of("node"), ...of("edge")];
}

/** These types as a choice, one of a kind as its name; null for none. */
export function choiceOf(types: HiddenType[]): HideChoice | null {
  const of = (kind: "node" | "edge") => {
    const names = types.filter((t) => t.kind === kind).map((t) => t.type);
    return names.length === 0 ? {} : { [kind]: names.length === 1 ? names[0] : names };
  };
  return types.length === 0 ? null : { ...of("node"), ...of("edge") };
}

/**
 * A layout's layers, as kosmeo returns them with `hide`, in the graph's node and edge order: `layer` 0 is the
 * visible layer and -1, -2 … the lower ones; `opacity` per node (the same within a layer); `derived` as [a, b, via]
 * node index triples, a derived relationship from a to b through the hidden node via.
 */
export interface LayerData {
  layer: Int8Array;
  /** One per node and then one per edge, in the graph's order: edges of a hidden type sit on a lower layer too. */
  edgeLayer?: Int8Array;
  opacity: Float32Array;
  derived: Uint32Array;
  hidden: HiddenChoice | null;
  /** Every hidden type, node types first; empty when nothing is hidden. */
  hiddenTypes?: HideCandidate[];
  /** With `hide: "auto"`: every type kosmeo scored, best first, also when it hid none. */
  hideCandidates?: HideCandidate[];
}

/** A derived relationship's width, as a share of a plain relationship's (1 px, or its framed width): half, so it reads as
 * running behind. Written as its `edgeWidth`, which the renderer draws. */
export const DERIVED_SIZE = 0.5;

/** A relationship's alpha at the density's `edgeAlpha`: a derived one takes half, lighter than the edges beside it. */
export const inkAlphaOf = (attrs: { derived?: unknown }, edgeAlpha: number): number => (attrs.derived === true ? edgeAlpha / 2 : edgeAlpha);

/** A derived relationship's key starts so; derivedEdgeOf tells one apart by its `derived` attribute, not by its key. */
const DERIVED = "derived:";

/** The opacity of a node on a lower layer when kosmeo gives none. */
export const LOWER_OPACITY = 0.25;

/**
 * Writes `data` into the graph: each node and edge on a lower layer gets `background` and `layerOpacity`, and each
 * derived relationship is added as a thin, solid edge with `derived` and `via` (the hidden node's id). Any layers written
 * before are cleared first. The derived edges take their colours from the next paintGraph.
 */
export function applyLayers(graph: MultiDirectedGraph, data: LayerData): void {
  clearLayers(graph);
  const ids = graph.nodes();
  ids.forEach((id, i) => {
    if ((data.layer[i] ?? 0) < 0) graph.mergeNodeAttributes(id, { background: true, layerOpacity: data.opacity[i] ?? LOWER_OPACITY });
  });
  // An edge sits on its own layer when kosmeo gives one, else on the lower of its ends
  graph.edges().forEach((edge, i) => {
    const own = data.edgeLayer?.[i];
    const low =
      own !== undefined ? own < 0 : graph.getNodeAttribute(graph.source(edge), "background") || graph.getNodeAttribute(graph.target(edge), "background");
    if (!low) return;
    const ends = [graph.source(edge), graph.target(edge)].map((n) => graph.getNodeAttribute(n, "layerOpacity") ?? LOWER_OPACITY);
    graph.mergeEdgeAttributes(edge, { background: true, layerOpacity: Math.min(...ends) });
  });
  // The alpha the density pass gave every plain edge, and the widths a framed box did: a new derived edge takes its share
  // now, not its own until the next pass or zoom
  const plain = graph.findEdge(() => true);
  const { inkAlpha, edgeWidth = 1, litEdgeWidth } = { ...(plain && graph.getEdgeAttributes(plain)) };
  const drawn = {
    edgeWidth: DERIVED_SIZE * edgeWidth,
    litEdgeWidth,
    ...(inkAlpha >= 0 && { inkAlpha: inkAlphaOf({ derived: true }, inkAlpha) }),
  };
  const added = new Set<string>();
  for (let k = 0; k + 2 < data.derived.length; k += 3) {
    const [a, b, via] = [ids[data.derived[k]], ids[data.derived[k + 1]], ids[data.derived[k + 2]]];
    const triple = `${a}>${b}~${via}`;
    if (a === undefined || b === undefined || via === undefined || added.has(triple)) continue;
    added.add(triple);
    // A result's own edge may already have the key: the derived one takes the next free one
    let key = `${DERIVED}${triple}`;
    for (let n = 1; graph.hasEdge(key); n++) key = `${DERIVED}${triple}#${n}`;
    graph.addDirectedEdgeWithKey(key, a, b, { derived: true, via, head: "none", relType: "", ...drawn });
  }
}

/** Takes every layer and derived relationship off the graph again. */
export function clearLayers(graph: MultiDirectedGraph): void {
  for (const edge of graph.filterEdges((_edge, attrs) => attrs.derived === true)) graph.dropEdge(edge);
  graph.forEachNode((id, attrs) => {
    if (attrs.background) {
      graph.removeNodeAttribute(id, "background");
      graph.removeNodeAttribute(id, "layerOpacity");
    }
  });
  graph.forEachEdge((edge, attrs) => {
    if (attrs.background) {
      graph.removeEdgeAttribute(edge, "background");
      graph.removeEdgeAttribute(edge, "layerOpacity");
    }
  });
}

/** A node on a lower layer. */
export const isBackground = (graph: MultiDirectedGraph, id: string): boolean => graph.hasNode(id) && graph.getNodeAttribute(id, "background") === true;

/**
 * The nodes and edges a selection raises: the lower layer's neighbours of each selected node, with the edges that join
 * them to it, drawn at full strength and pickable while the selection lasts. A selected node on the lower layer is
 * raised itself.
 */
export function raisedOf(graph: MultiDirectedGraph, selected: Iterable<string>): { nodes: Set<string>; edges: Set<string> } {
  const nodes = new Set<string>();
  const edges = new Set<string>();
  for (const id of selected) {
    // A selected relationship on the lower layer is raised itself
    if (!graph.hasNode(id)) {
      if (graph.hasEdge(id) && graph.getEdgeAttribute(id, "background") === true) edges.add(id);
      continue;
    }
    if (isBackground(graph, id)) nodes.add(id);
    graph.forEachEdge(id, (edge, attrs, source, target) => {
      const other = source === id ? target : source;
      if (attrs.background || isBackground(graph, other)) {
        edges.add(edge);
        if (isBackground(graph, other)) nodes.add(other);
      }
    });
  }
  return { nodes, edges };
}

/** A derived relationship's ends and the hidden node it goes through, or null for any other id. */
export function derivedEdgeOf(graph: MultiDirectedGraph, id: string): { source: string; target: string; via: string } | null {
  if (!graph.hasEdge(id) || graph.getEdgeAttribute(id, "derived") !== true) return null;
  return { source: graph.source(id), target: graph.target(id), via: graph.getEdgeAttribute(id, "via") as string };
}
