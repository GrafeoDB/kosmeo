import type { MultiDirectedGraph } from "graphology";
import { displayName, type CaptionOf } from "./display.js";
import { toJson } from "./json.js";
import type { GraphNode } from "./data.js";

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

/** The ids whose position lies in the box, its edges included; the corners may come in either order. */
export function nodesInBox(positions: Map<string, { x: number; y: number }>, box: { x0: number; y0: number; x1: number; y1: number }): string[] {
  const [left, right] = box.x0 <= box.x1 ? [box.x0, box.x1] : [box.x1, box.x0];
  const [top, bottom] = box.y0 <= box.y1 ? [box.y0, box.y1] : [box.y1, box.y0];
  const ids: string[] = [];
  for (const [id, p] of positions) if (p.x >= left && p.x <= right && p.y >= top && p.y <= bottom) ids.push(id);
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
