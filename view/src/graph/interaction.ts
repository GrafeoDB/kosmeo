import type { MultiDirectedGraph } from "graphology";
import { displayName, type CaptionOf } from "./display.js";
import { toJson } from "./json.js";
import type { EdgeInput, GraphNode } from "./data.js";

/** What a right-click, a long press or a double click landed on; on the stage, with the point in graph coordinates. */
export type GraphTarget = { kind: "node"; id: string } | { kind: "edge"; id: string } | { kind: "stage"; graph: { x: number; y: number } };

/** Whether the node's caption (default `displayName`), one of its labels or a property value contains the text, ignoring case. */
export function matchesHighlight(node: GraphNode, text: string, caption: CaptionOf = displayName): boolean {
  const needle = text.toLowerCase();
  if (needle === "") return false;
  const hit = (value: string) => value.toLowerCase().includes(needle);
  if (hit(caption(node)) || node.labels.some(hit)) return true;
  return Object.values(node.properties).some((v) => v !== null && v !== undefined && hit(typeof v === "object" ? toJson(v) : String(v)));
}

/** Whether `navigator.platform` names an Apple one: macOS, or iPadOS and iOS (an iPad in desktop mode says "MacIntel"). */
const applePlatform = () => typeof navigator !== "undefined" && /Mac|iPhone|iPad|iPod/.test(navigator.platform);

/**
 * Whether a click with these keys adds a node to the selection (or takes it out): Shift anywhere, Cmd on macOS and iOS,
 * Ctrl elsewhere. Ctrl+click on a Mac is the context menu. `apple` left out is read from the platform at each call.
 */
export function addsToSelection(keys: { shiftKey: boolean; ctrlKey: boolean; metaKey: boolean }, apple = applePlatform()): boolean {
  return keys.shiftKey || (apple ? keys.metaKey : keys.ctrlKey);
}

/** The ids whose position lies in the box, its edges included; the corners may come in either order. */
export function nodesInBox(positions: Map<string, { x: number; y: number }>, box: { x0: number; y0: number; x1: number; y1: number }): string[] {
  const [left, right] = box.x0 <= box.x1 ? [box.x0, box.x1] : [box.x1, box.x0];
  const [top, bottom] = box.y0 <= box.y1 ? [box.y0, box.y1] : [box.y1, box.y0];
  const ids: string[] = [];
  for (const [id, p] of positions) if (p.x >= left && p.x <= right && p.y >= top && p.y <= bottom) ids.push(id);
  return ids;
}

/**
 * The edges among a selection, in the order of `edges`: each with both ends among `ids` and `drawn(index)`, as its `id`,
 * or `[source, target]` for one given without an `id`. A parallel edge is one entry per edge, a self-loop counts.
 */
export function edgesAmong(edges: readonly EdgeInput[], ids: readonly string[], drawn: (index: number) => boolean): (string | [string, string])[] {
  const among = new Set(ids);
  const found: (string | [string, string])[] = [];
  if (among.size === 0) return found;
  edges.forEach((edge, i) => {
    if (among.has(edge.source) && among.has(edge.target) && drawn(i)) found.push(edge.id ?? [edge.source, edge.target]);
  });
  return found;
}

/**
 * The ids whose position lies inside the polygon, by the even-odd rule, so the middle of a path that crosses itself is
 * out; the path closes from its last point to its first. Fewer than three points enclose nothing.
 */
export function nodesInPolygon(positions: Map<string, { x: number; y: number }>, polygon: readonly { x: number; y: number }[]): string[] {
  const ids: string[] = [];
  if (polygon.length < 3) return ids;
  for (const [id, { x, y }] of positions) {
    let inside = false;
    // A ray to the right: each side it crosses flips inside and out
    for (let i = 0, j = polygon.length - 1; i < polygon.length; j = i++) {
      const [a, b] = [polygon[i], polygon[j]];
      if (a.y > y !== b.y > y && x < ((b.x - a.x) * (y - a.y)) / (b.y - a.y) + a.x) inside = !inside;
    }
    if (inside) ids.push(id);
  }
  return ids;
}

/** The node with its neighbours, and its edges (each once, self-loops and parallel edges included). */
export function neighbourhood(graph: MultiDirectedGraph, id: string): { nodes: Set<string>; edges: Set<string> } {
  const nodes = new Set([id, ...graph.neighbors(id)]);
  return { nodes, edges: new Set(graph.edges(id)) };
}

export type Direction = "up" | "down" | "left" | "right";

/**
 * The node nearest `from` on the side an arrow key points to, in screen pixels (y down): the offset along the arrow
 * must be positive, and the distance off its axis counts double. Nodes within 45 degrees of the arrow come first, so
 * a node nearly straight below is not "right". Ties go to the first in `points`; null when no node lies that way or
 * `from` is not in `points`.
 */
export function nearestInDirection(from: string, points: Map<string, { x: number; y: number }>, direction: Direction): string | null {
  const at = points.get(from);
  if (!at) return null;
  let best: string | null = null;
  let bestOut = true;
  let bestScore = Number.POSITIVE_INFINITY;
  for (const [id, p] of points) {
    const dx = p.x - at.x;
    const dy = p.y - at.y;
    const [along, across] = direction === "right" ? [dx, dy] : direction === "left" ? [-dx, dy] : direction === "down" ? [dy, dx] : [-dy, dx];
    if (along <= 0) continue;
    // Outside the 45 degree cone a node only wins when nothing lies inside it; distance ranks within each tier
    const out = along < Math.abs(across);
    const score = along * along + 4 * across * across;
    if ((bestOut && !out) || (out === bestOut && score < bestScore)) {
      best = id;
      bestOut = out;
      bestScore = score;
    }
  }
  return best;
}
