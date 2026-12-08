import type { MultiDirectedGraph } from "graphology";
import circular from "graphology-layout/circular.js";
import random from "graphology-layout/random.js";
import type { GraphData } from "./data.js";
import { bloomSeeds } from "./layout-quality.js";
import { seedPosition } from "./model.js";

import type { EnginePreset } from "./layout.js";

export type LayoutName = "circular" | "random" | "given" | EnginePreset;

type Point = { x: number; y: number };

/** Room per node in the circular and random layouts, about what the earlier engine left between joined nodes. */
const ROOM = 40;

/** Every node on one circle around the origin, in graph order, at equal angles. */
export function circularLayout(graph: MultiDirectedGraph): void {
  circular.assign(graph, { scale: Math.max(ROOM, (graph.order * ROOM) / (2 * Math.PI)) });
}

/** Every node at a random spot in a square that grows with the node count; the same seed gives the same layout. */
export function randomLayout(graph: MultiDirectedGraph, seed = 1): void {
  // mulberry32: a small seeded generator, so a layout can be repeated
  let state = seed >>> 0;
  const rng = () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  random.assign(graph, { rng, scale: Math.sqrt(graph.order) * ROOM });
}

/** How far apart seeded nodes start, in anchor sizes: along a ring and from one ring to the next. */
const SEED_GAP = 2.5;

/** A box in SVG terms: x and y of its top-left corner, y growing down. */
export interface ViewBox {
  x: number;
  y: number;
  width: number;
  height: number;
}

/**
 * Every node at its `position` from the result; a node without one keeps the spot it has (the seed spiral's), which
 * in a box is moved to the box's middle. In a box, the positions are the box's, y growing down as in SVG, so y is
 * flipped for the graph, whose y grows up.
 */
export function givenLayout(graph: MultiDirectedGraph, result: GraphData, box: ViewBox | null): void {
  const given = new Set<string>();
  for (const n of result.nodes) {
    const at = n.position;
    if (!at || !graph.hasNode(n.id) || !Number.isFinite(at.x) || !Number.isFinite(at.y)) continue;
    graph.mergeNodeAttributes(n.id, { x: at.x, y: box ? -at.y : at.y });
    given.add(n.id);
  }
  if (!box) return;
  // Its spot on the seed spiral by graph order, around the box's middle: the same spot each time it is laid out
  const middle = { x: box.x + box.width / 2, y: -(box.y + box.height / 2) };
  let index = 0;
  graph.forEachNode((id) => {
    const seed = seedPosition(index++);
    if (!given.has(id)) graph.mergeNodeAttributes(id, { x: middle.x + seed.x, y: middle.y + seed.y });
  });
}

/** The graph-space bounds of a box given in SVG terms, for Sigma's custom bounding box. */
export function viewBoxBounds(box: ViewBox): { x: [number, number]; y: [number, number] } {
  return { x: [box.x, box.x + box.width], y: [0 - (box.y + box.height), 0 - box.y] };
}

/**
 * Starting spots for new nodes around an anchor: rings from 4 times its size outward, 2.5 times its size apart, and
 * the nodes on a ring at least as far apart (two rings, within 8 times its size, hold 23).
 */
export function seedAround(anchor: Point & { size: number }, ids: string[]): Map<string, Point> {
  const out = new Map<string, Point>();
  let next = 0;
  for (let ring = 0; next < ids.length; ring++) {
    const radius = anchor.size * (4 + SEED_GAP * ring);
    // bloomSeeds leaves count + 1 equal steps around the ring: each chord at least the gap
    const steps = Math.floor(Math.PI / Math.asin((SEED_GAP * anchor.size) / (2 * radius)));
    const fits = Math.max(1, steps - 1);
    const batch = ids.slice(next, next + fits);
    bloomSeeds(anchor, [], batch.length, radius).forEach((at, i) => out.set(batch[i], at));
    next += batch.length;
  }
  return out;
}

/**
 * Carries a placement over to the graph of the next result: the nodes `previous` shows keep where they are there. The
 * new ones are seeded around `anchorId` (to be laid out next), or under `still` (no layout to follow) go to their
 * `position` hint or next to their first placed neighbour, on its open side (with neither, to the middle of what was
 * shown, several spread around it). Returns the nodes that kept their place.
 */
export function placeFrom(
  graph: MultiDirectedGraph,
  previous: MultiDirectedGraph,
  result: GraphData,
  { anchorId = null, still = false }: { anchorId?: string | null; still?: boolean },
): Map<string, Point> {
  const kept = new Map<string, Point>();
  const fresh: string[] = [];
  graph.forEachNode((id) => {
    if (!previous.hasNode(id)) return void fresh.push(id);
    const { x, y } = previous.getNodeAttributes(id);
    graph.mergeNodeAttributes(id, { x, y });
    kept.set(id, { x, y });
  });
  if (kept.size === 0 || fresh.length === 0) return kept;
  const placed = new Set(kept.keys());
  const at = (id: string) => graph.getNodeAttributes(id) as Point & { size: number };
  // The centre of what was shown, for a new node with nothing placed to go next to
  let mx = 0,
    my = 0;
  for (const p of kept.values()) [mx, my] = [mx + p.x / kept.size, my + p.y / kept.size];
  const middle = { x: mx, y: my };

  if (!still) {
    const anchor = anchorId !== null && kept.has(anchorId) ? at(anchorId) : { ...middle, size: at(fresh[0]).size };
    for (const [id, p] of seedAround(anchor, fresh)) graph.mergeNodeAttributes(id, p);
    return kept;
  }
  const hints = new Map(result.nodes.map((n) => [n.id, n.position]));
  // The new nodes with no hint and nothing placed beside them: one goes to the middle, several around it, apart
  const seen = new Set(placed);
  const alone = fresh.filter((id) => {
    const lone = !hints.get(id) && !graph.neighbors(id).some((n) => seen.has(n));
    seen.add(id);
    return lone;
  });
  const spread = alone.length > 1 ? seedAround({ ...middle, size: at(alone[0]).size }, alone) : new Map<string, Point>();
  for (const id of fresh) {
    const hint = hints.get(id);
    const near = graph.neighbors(id).find((n) => placed.has(n));
    if (hint) graph.mergeNodeAttributes(id, { x: hint.x, y: hint.y });
    else if (near === undefined) graph.mergeNodeAttributes(id, spread.get(id) ?? middle);
    else {
      const from = at(near);
      const angles = graph
        .neighbors(near)
        .filter((n) => placed.has(n))
        .map((n) => Math.atan2(at(n).y - from.y, at(n).x - from.x));
      graph.mergeNodeAttributes(id, bloomSeeds(from, angles, 1, 4 * from.size)[0]);
    }
    placed.add(id);
  }
  return kept;
}
