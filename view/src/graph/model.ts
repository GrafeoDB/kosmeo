import { MultiDirectedGraph } from "graphology";
import { mixOver } from "../colour/mix.js";
import type { CategoryRegistry } from "../colour/slots.js";
import { categoryOf, displayName, type CaptionOf, type CategoryOf } from "./display.js";
import type { GraphData } from "./data.js";
import { OTHER_LABEL } from "./texts.js";
import type { LabelStyles } from "../style/label-style.js";
import type { Palette } from "../theme/types.js";
import type { DensityLook } from "./density.js";

/** Node radius from its degree: grows with the square root, capped at 14. */
export function nodeSize(degree: number): number {
  return Math.min(14, 5 + 1.5 * Math.sqrt(degree));
}

/** A phyllotaxis spiral, so the layout start is deterministic. */
export function seedPosition(index: number): { x: number; y: number } {
  const r = 10 * Math.sqrt(index);
  const theta = index * 2.39996;
  return { x: r * Math.cos(theta), y: r * Math.sin(theta) };
}

// The CategoryOf each graph's `category` attributes were last written with
const categorisedWith = new WeakMap<MultiDirectedGraph, CategoryOf>();

/**
 * The result graph: each node once (however many rows repeat it), an edge only when both ends are in the result,
 * parallel edges and self-loops kept. Each node's `category` is `of(node)` (default: its first label) and its `label` is
 * `caption(node)` (default: `displayName`). Never throws on a malformed result. The graph's `left` attribute holds the
 * places in `result.edges` of the edges left out.
 */
export function buildGraph<T extends GraphData>(result: T, of: CategoryOf = categoryOf, caption: CaptionOf = displayName): MultiDirectedGraph {
  const graph = new MultiDirectedGraph();
  categorisedWith.set(graph, of);
  for (const n of result.nodes) {
    if (graph.hasNode(n.id)) continue;
    graph.addNode(n.id, {
      label: caption(n),
      category: of(n),
      size: nodeSize(0),
      ...seedPosition(graph.order),
    });
  }
  const left = new Set<number>();
  for (const [at, e] of result.edges.entries()) {
    if (graph.hasEdge(e.id) || !graph.hasNode(e.source) || !graph.hasNode(e.target)) {
      left.add(at);
      continue;
    }
    graph.addDirectedEdgeWithKey(e.id, e.source, e.target, { type: "arrow", relType: e.type, size: 1 });
  }
  graph.setAttribute("left", left);
  graph.forEachNode((id) => graph.setNodeAttribute(id, "size", nodeSize(graph.degree(id))));
  return graph;
}

/** Write each node's `category` again with `of`; nothing to do when the graph already has it. Never moves a node. */
export function categorise(graph: MultiDirectedGraph, result: GraphData, of: CategoryOf): void {
  if (categorisedWith.get(graph) === of) return;
  categorisedWith.set(graph, of);
  const seen = new Set<string>();
  for (const n of result.nodes) {
    if (seen.has(n.id) || !graph.hasNode(n.id)) continue;
    seen.add(n.id);
    graph.setNodeAttribute(n.id, "category", of(n));
  }
}

/** Outside the selection, the graph is dimmed to this share of its colour over the background. */
export const DIM = 0.28;

/** How far what a match leaves out fades, as the home page fades it (its opacity, and its caption's colour). */
export const FADED = 0.18;

/**
 * The tone of an edge type: the input grey (the default for every type, 3:1 on the stage), or `--gu-edge-strong`, the
 * stronger one (4.5:1). "border-strong" is deprecated: it was a fainter tone, below 3:1, and now draws as "input".
 */
export type EdgeTone = "input" | "edge-strong" | "border-strong";

/**
 * How the graph is drawn beyond the theme: GraphView's look props. Every field missing is the default look; the
 * density fields (DensityLook) are "auto" when missing.
 */
export interface GraphLook extends DensityLook {
  /** The colour behind the graph, which the node fills mix over (default "background"). */
  stage?: "background" | "surface";
  /** Each edge's tone by its type (default "input" for all). */
  edgeTone?(type: string): EdgeTone;
  /** Arrowheads at the target end (default true). */
  arrows?: boolean;
  /** The colour of a match's edges (default "highlight"). */
  litTone?: "highlight" | "spark";
}

/**
 * Set the theme colours: the ring (`color`, `borderColor`) and the fill on nodes, `color` on edges, each with the
 * colours its states draw (`dimBorderColor`, `dimFillColor`, `selectionColor`, `labelColor`, `dimLabelColor`,
 * `matchLabelColor`; `dimColor`, `litColor`, `matchColor`), and each edge's `head`, from the theme and the `look`.
 * The 2D styles only read attributes, so Sigma never re-styles every element on a zoom. Safe to call again on a theme
 * switch; it never writes `x`, `y` or `size`.
 */
export function paintGraph(graph: MultiDirectedGraph, registry: CategoryRegistry, palette: Palette, look: GraphLook = {}): void {
  const stage = look.stage === "surface" ? palette.surface : palette.background;
  // A handful of distinct colours, mixed once per call
  const mixes = new Map<string, string>();
  const mix = (colour: string, share: number) => {
    const key = `${colour} ${share}`;
    let out = mixes.get(key);
    if (out === undefined) {
      out = mixOver(colour, stage, share);
      mixes.set(key, out);
    }
    return out;
  };
  const dimLabel = mix(palette.label, DIM);
  const fadeLabel = mix(palette.label, FADED);
  graph.forEachNode((id, attrs) => {
    const ring = registry.colorFor(attrs.category ?? null, palette);
    const fill = mixOver(ring, stage, 0.38);
    graph.mergeNodeAttributes(id, {
      color: ring,
      borderColor: ring,
      fillColor: fill,
      dimBorderColor: mix(ring, DIM),
      dimFillColor: mix(fill, DIM),
      selectionColor: palette.selection,
      // The highlight, not the focus ring colour: in dark the ring colour is darker than most node rings
      cursorColor: palette.highlight,
      labelColor: palette.label,
      dimLabelColor: dimLabel,
      // A match's nodes name themselves in the foreground, as the home page lights them; the rest fade with their node
      matchLabelColor: palette.selection,
      fadeLabelColor: fadeLabel,
      // A framed caption sits on a backing in the stage colour, so no relationship runs through its text
      labelBackground: stage,
    });
  });
  const head = look.arrows === false ? "none" : "arrow";
  const matchColor = look.litTone === "spark" ? (palette.spark ?? palette.highlight) : palette.highlight;
  const tones = new Map<string, { color: string; dimColor: string; litColor: string; matchColor: string; head: string }>();
  // Each category's tinted edge colour per tone: its ring, half mixed into the tone's grey
  const tinted = new Map<string, { color: string; dimColor: string }>();
  const tintOf = (ring: string, base: { color: string }) => {
    const key = `${ring} ${base.color}`;
    let out = tinted.get(key);
    if (out === undefined) {
      const color = mixOver(ring, base.color, EDGE_TINT);
      out = { color, dimColor: mix(color, DIM) };
      tinted.set(key, out);
    }
    return out;
  };
  const tint = tintsEdges(graph, look);
  const toneOf = (tone: EdgeTone) => {
    let out = tones.get(tone);
    if (out === undefined) {
      const color = tone === "edge-strong" ? (palette.strongEdge ?? palette.edge) : palette.edge;
      out = { color, dimColor: mix(color, DIM), litColor: palette.highlight, matchColor, head };
      tones.set(tone, out);
    }
    return out;
  };
  graph.forEachEdge((id, attrs, _s, _t, from, to) => {
    const base = toneOf(look.edgeTone?.(attrs.relType ?? "") ?? "input");
    const same = tint && from.category != null && from.category === to.category;
    graph.mergeEdgeAttributes(id, {
      ...base,
      ...(same ? tintOf(from.color, base) : {}),
      // A derived relationship (2.5D) has no direction of its own, so no head
      ...(attrs.derived === true ? { head: "none" } : {}),
    });
  });
}

/** How much of a category's colour an edge inside it takes, over the edge grey. */
export const EDGE_TINT = 0.5;

/** Whether paintGraph tints the edges: asked for, or "auto" with nodes of 2 categories or more. */
export function tintsEdges(graph: MultiDirectedGraph, look: GraphLook): boolean {
  if (look.edgeTint === "off") return false;
  let first: string | null | undefined;
  return graph.someNode((_id, attrs) => {
    const category = (attrs.category as string | null | undefined) ?? null;
    if (first === undefined) first = category;
    return category !== first;
  });
}

export interface LegendEntry {
  category: string | null;
  name: string;
  count: number;
  /** Under a filter (GraphView's `shown`), how many of the `count` nodes are shown; only where some are left out. */
  shown?: number;
  slot: number | null;
}

/** Whether a node's category is drawn in the Other bucket: no label, or no colour slot left (and none chosen). */
export function inOtherBucket(category: string | null, registry: CategoryRegistry, styles: LabelStyles = {}): boolean {
  return category === null || (registry.slot(category) === null && styles[category]?.slot !== "other");
}

/**
 * The assigned categories in slot order, then the categories the user moved to Other (each on its own, so its
 * swatch stays to change it back), then one "Other" entry summing the rest (omitted when empty). With `out`, the nodes
 * a filter leaves out, each entry that loses some also says how many of its nodes are `shown`.
 */
export function legendEntries(graph: MultiDirectedGraph, registry: CategoryRegistry, styles: LabelStyles = {}, out?: ReadonlySet<string>): LegendEntry[] {
  const bySlot = new Map<number, LegendEntry>();
  const chosen = new Map<string, LegendEntry>();
  const otherEntry: LegendEntry = { category: null, name: OTHER_LABEL, count: 0, slot: null };
  const left = new Map<LegendEntry, number>();
  graph.forEachNode((id, attrs) => {
    const category: string | null = attrs.category ?? null;
    const slot = category === null ? null : registry.slot(category);
    let entry: LegendEntry;
    if (category !== null && slot === null && styles[category]?.slot === "other") {
      entry = chosen.get(category) ?? { category, name: category, count: 0, slot: null };
      chosen.set(category, entry);
    } else if (category === null || slot === null) {
      entry = otherEntry;
    } else {
      entry = bySlot.get(slot) ?? { category, name: category, count: 0, slot };
      bySlot.set(slot, entry);
    }
    entry.count++;
    if (out?.has(id)) left.set(entry, (left.get(entry) ?? 0) + 1);
  });
  for (const [entry, gone] of left) entry.shown = entry.count - gone;
  const entries = [...bySlot.values()].sort((a, b) => (a.slot ?? 0) - (b.slot ?? 0));
  entries.push(...[...chosen.values()].sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0)));
  if (otherEntry.count > 0) entries.push(otherEntry);
  return entries;
}
