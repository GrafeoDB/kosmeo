import type { MultiDirectedGraph } from "graphology";
import { toJson } from "../graph/json.js";
import type { SlotChoice } from "../colour/slots.js";
import { categoryOf, displayName, type CaptionOf, type CategoryOf } from "../graph/display.js";
import type { GraphData, GraphNode } from "../graph/data.js";
import { nodeSize } from "../graph/model.js";
import { drawnSize, FRAMED_LIT_RING, FRAMED_RING, framedSize, type NodeShape } from "../graph/shapes.js";

export type NodeSize = "auto" | "small" | "medium" | "large";

/**
 * How a label's nodes look. Every field is optional: a missing one is the automatic style (the registry's colour,
 * `displayName` as the caption, the size by degree, a circle).
 */
export interface LabelStyle {
  /** A data colour slot (0 to 7, so `2` is "Colour 3") or "other". */
  slot?: SlotChoice;
  /** The property that names the node on the graph. */
  caption?: string;
  /** One of the fixed sizes, or a radius in screen pixels from 3 to 24. */
  size?: NodeSize | number;
  /** The node's outline in the 2D view (the 3D view draws spheres); missing is the preset's for the label's slot, else "circle". */
  shape?: NodeShape;
}

/** Styles by label (the node category, its first label). The app keeps them; the package never stores them. */
export type LabelStyles = Record<string, LabelStyle>;

/** The fixed node radii in screen pixels; "auto" keeps `nodeSize(degree)`. */
export const SIZE_PX = { small: 5, medium: 8, large: 12 } as const;

/** How much larger the 2D view draws the keyboard cursor's node (its `cursorSize` attribute). */
const CURSOR_SCALE = 1.5;

/** A slot colour as a token reference (null is Other), so a swatch follows the theme without a repaint. */
export function swatchColour(slot: number | null, other = "var(--gu-input)"): string {
  return slot === null ? other : `var(--gu-data-${slot + 1})`;
}

/** The colour a swatch draws, from the theme's palette, for its `data-colour`; undefined without a theme. */
export function resolvedColour(slot: number | null, palette: { data: string[]; other: string } | undefined): string | undefined {
  if (!palette) return undefined;
  return slot === null ? palette.other : palette.data[slot];
}

/** The property keys of the nodes in a category (`of`, default their first label), sorted and unique. */
export function propertyKeysOf<T extends GraphData>(result: T, category: string, of: CategoryOf = categoryOf): string[] {
  const keys = new Set<string>();
  for (const n of result.nodes) {
    if (of(n) === category) for (const key of Object.keys(n.properties)) keys.add(key);
  }
  return [...keys].sort();
}

/** A property value as caption text; null for a value that cannot name a node. */
function captionText(value: unknown): string | null {
  if (value === null || value === undefined) return null;
  if (typeof value === "string") return value.trim() === "" ? null : value;
  if (typeof value === "number" || typeof value === "boolean" || typeof value === "bigint") return String(value);
  // toJson writes nested bigints as digits and never throws
  return toJson(value);
}

/**
 * Write each node's `label` (the chosen caption property, else `nameOf(node)`, default `displayName`), `size` (a fixed size or a radius in
 * pixels, else by degree; as drawn for its shape) and `shape` (the style's, else `presetShape` of its category, else a
 * circle). Safe to call again on every style change; it never writes `x` or `y`, so nothing moves.
 */
export function applyStyles<T extends GraphData>(
  graph: MultiDirectedGraph,
  result: T,
  styles: LabelStyles,
  nameOf: CaptionOf = displayName,
  presetShape: (category: string) => NodeShape | undefined = () => undefined,
): void {
  const byId = new Map<string, GraphNode>();
  for (const n of result.nodes) if (!byId.has(n.id)) byId.set(n.id, n);
  graph.forEachNode((id, attrs) => {
    const node = byId.get(id);
    const category: string | null = attrs.category ?? null;
    const style = category === null ? undefined : styles[category];
    const caption = style?.caption && node ? captionText(node.properties[style.caption]) : null;
    const label = caption ?? (node ? nameOf(node) : id);
    const shape = style?.shape ?? (category === null ? undefined : presetShape(category)) ?? "circle";
    const given = typeof style?.size === "number" ? style.size : style?.size && style.size !== "auto" ? SIZE_PX[style.size] : nodeSize(graph.degree(id));
    const size = drawnSize(shape, given);
    // The size the 2D view draws the keyboard cursor's node at: a cue that is not colour
    const cursorSize = size * CURSOR_SCALE;
    // The sizes the 2D view draws in a framed box, where the ring is centred on the node's edge (plain and lit)
    const framed = framedSize(shape, size, FRAMED_RING);
    const framedLit = framedSize(shape, size, FRAMED_LIT_RING);
    if (
      attrs.label !== label ||
      attrs.size !== size ||
      attrs.cursorSize !== cursorSize ||
      attrs.shape !== shape ||
      attrs.framedSize !== framed ||
      attrs.framedLitSize !== framedLit
    ) {
      graph.mergeNodeAttributes(id, { label, size, cursorSize, shape, framedSize: framed, framedLitSize: framedLit });
    }
  });
}
