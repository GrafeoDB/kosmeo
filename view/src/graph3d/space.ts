// The 3D view's units: points, the link length kosmeo lays out at, the spheres' radius and the camera's fit distance.
// Pure math (no three.js, no DOM), so the tests run it in Node.

import { LABEL_EDGE } from "../graph/labels.js";

/** A point in layout units. */
export type Point3 = [number, number, number];

export interface Vec3 {
  x: number;
  y: number;
  z: number;
}

export interface LayoutNode {
  id: string;
  /** The node's drawn size (the 2D view's radius in pixels, 5 to 14); larger nodes keep more room. Default 8. */
  size?: number;
}

/** A default-size node's sphere radius, as a share of the link length: the 3D view draws it, kosmeo keeps it clear. */
export const SPHERE_RADIUS = 0.15;

/** Rest length of an edge from the node count: in a 3D cloud of n nodes the average spacing grows like cbrt(n). */
export function autoLinkDistance(nodeCount: number): number {
  return Math.min(60, Math.max(8, 12 * Math.cbrt(Math.max(nodeCount, 1))));
}

/** The positions array (3 per node, in node order) as a map from node id. */
export function toPositions(nodes: { id: string }[], positions: ArrayLike<number>): Map<string, Point3> {
  return new Map(nodes.map((node, i) => [node.id, [positions[i * 3], positions[i * 3 + 1], positions[i * 3 + 2]]]));
}

/**
 * How far from `center` a camera with a vertical field of view of `fovDeg` (and the canvas's `aspect`, width over
 * height) stands to see every point: the cloud's radius over the sine of the tighter half-angle, plus a small margin
 * for the node spheres.
 */
export function fitDistance(points: Iterable<Vec3>, center: Vec3, fovDeg: number, aspect: number): number {
  let radius = 0;
  for (const p of points) radius = Math.max(radius, Math.hypot(p.x - center.x, p.y - center.y, p.z - center.z));
  const halfV = (fovDeg * Math.PI) / 360;
  const half = aspect < 1 ? Math.atan(Math.tan(halfV) * aspect) : halfV;
  return (radius / Math.sin(half)) * 1.08;
}

/** What lies over the stage: the pixels taken along its top, and the floats at its foot, in stage pixels. */
export interface Clearance {
  top: number;
  feet: { left: number; top: number; right: number }[];
}

/**
 * The band of a stage the graph is framed in, as a share of the height, and how far its middle sits below the stage's
 * (negative: above it). Under the floats along the top; above those at the foot only where the fitted cloud, a circle,
 * would touch one, as on most stages it stays out of the corners. Never under a third, then clear of the top first.
 */
export function fitBand(width: number, height: number, top: number, feet: Clearance["feet"]): { share: number; lowered: number } {
  if (!(height > 0)) return { share: 1, lowered: 0 };
  const from = Math.min(Math.max(top, 0), (2 * height) / 3);
  const middle = (from + height) / 2;
  const radius = Math.min(width, height - from) / 2;
  const touches = feet.some((f) => Math.hypot(Math.max(f.left - width / 2, width / 2 - f.right, 0), Math.max(f.top - middle, 0)) < radius);
  const to = touches ? Math.max(from + height / 3, Math.min(...feet.map((f) => f.top))) : height;
  return { share: (to - from) / height, lowered: (from + to) / 2 / height - 1 / 2 };
}

/** A node as the camera sees it: its centre and radius in canvas pixels, and its caption's size (one line unless given; no width, no caption). */
export interface CaptionPoint {
  i: number;
  x: number;
  y: number;
  r: number;
  width?: number;
  height?: number;
}

/** A caption's height, and the gap between a node's right side and its caption, in pixels. */
const CAPTION_HEIGHT = 14;
const CAPTION_GAP = 4;

/**
 * Where captions go on a `width` by `height` stage, given the nodes in view nearest first: right of their node, a
 * caption that would cross a nearer caption or a nearer node, or leave the stage, left out, so the near side of the cloud
 * reads cleanly. The `forced` nodes' captions are placed first, in their order, and always drawn, inside the stage: right
 * of the node, left, below or above, the first of them that covers no node and no forced caption before it, else the
 * one that covers least.
 */
export function captionPlaces(
  points: readonly CaptionPoint[],
  width: number,
  height: number,
  forced: readonly number[],
): { i: number; left: number; y: number }[] {
  const boxOf = (p: CaptionPoint, w: number) => {
    const half = (p.height ?? CAPTION_HEIGHT) / 2;
    return [p.x + p.r + CAPTION_GAP, p.y - half, p.x + p.r + CAPTION_GAP + w, p.y + half];
  };
  const taken: number[][] = [];
  const placed: { i: number; left: number; y: number }[] = [];
  for (const i of forced) {
    const chosen = points.find((p) => p.i === i);
    if (!chosen) continue;
    const { x, y, r, width: w = 0 } = chosen;
    const tall = chosen.height ?? CAPTION_HEIGHT;
    const reach = r + CAPTION_GAP;
    // The label layer clips: below or above it is centred and held between the stage's sides, beside it between its
    // top and foot
    const centred = Math.max(LABEL_EDGE, Math.min(x - w / 2, width - LABEL_EDGE - w));
    const beside = Math.min(Math.max(y, tall / 2), height - tall / 2);
    const above = { left: centred, y: y - reach - tall / 2 };
    const sides = [{ left: x + reach, y: beside }, { left: x - reach - w, y: beside }, { left: centred, y: y + reach + tall / 2 }, above].filter(
      (s) => s.left >= LABEL_EDGE && s.left + w <= width - LABEL_EDGE && s.y >= tall / 2 && s.y <= height - tall / 2,
    );
    // The other nodes, and the captions placed before
    const boxes = [...taken, ...points.flatMap((q) => (q === chosen ? [] : [[q.x - q.r, q.y - q.r, q.x + q.r, q.y + q.r]]))];
    /** The pixels of them a caption there lies over. */
    const covers = (s: { left: number; y: number }) => {
      const over = (b: number[]) =>
        Math.max(Math.min(s.left + w, b[2]) - Math.max(s.left, b[0]), 0) * Math.max(Math.min(s.y + tall / 2, b[3]) - Math.max(s.y - tall / 2, b[1]), 0);
      return boxes.reduce((sum, b) => sum + over(b), 0);
    };
    // No room anywhere (a node past the foot, a caption wider than the stage): above, held inside
    let best = { left: above.left, y: Math.min(Math.max(above.y, tall / 2), height - tall / 2) };
    let least = Infinity;
    for (const s of sides) {
      const over = covers(s);
      if (over < least) [best, least] = [s, over];
      if (over === 0) break;
    }
    taken.push([best.left, best.y - tall / 2, best.left + w, best.y + tall / 2]);
    placed.push({ i: chosen.i, ...best });
  }
  points.forEach((p, k) => {
    if (p.width === undefined || forced.includes(p.i)) return;
    const box = boxOf(p, p.width);
    if (box[0] < LABEL_EDGE || box[2] > width - LABEL_EDGE || box[1] < 0 || box[3] > height) return;
    const crosses = (b: number[]) => box[0] < b[2] && b[0] < box[2] && box[1] < b[3] && b[1] < box[3];
    if (taken.some(crosses)) return;
    if (points.slice(0, k).some((q) => crosses([q.x - q.r, q.y - q.r, q.x + q.r, q.y + q.r]))) return;
    taken.push(box);
    placed.push({ i: p.i, left: box[0], y: p.y });
  });
  return placed;
}
