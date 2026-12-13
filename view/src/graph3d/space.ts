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

/** A node as the camera sees it: its centre and radius in canvas pixels, and its caption's size (one line unless given). */
export interface CaptionPoint {
  i: number;
  x: number;
  y: number;
  r: number;
  width: number;
  height?: number;
}

/** A caption's height, and the gap between a node's right side and its caption, in pixels. */
const CAPTION_HEIGHT = 14;
const CAPTION_GAP = 4;

/**
 * Where captions go on a `width` by `height` stage, given the nodes in view nearest first: right of their node, a
 * caption that would cross a nearer caption or a nearer node, or leave the stage, left out, so the near side of the cloud
 * reads cleanly. The `selected` node's caption is placed first and always drawn: right of its node, else left, else
 * below it (above at the stage's foot), clear of its node and inside the stage.
 */
export function captionPlaces(
  points: readonly CaptionPoint[],
  width: number,
  height: number,
  selected: number | null,
): { i: number; left: number; y: number }[] {
  const boxOf = (p: CaptionPoint) => {
    const half = (p.height ?? CAPTION_HEIGHT) / 2;
    return [p.x + p.r + CAPTION_GAP, p.y - half, p.x + p.r + CAPTION_GAP + p.width, p.y + half];
  };
  const taken: number[][] = [];
  const placed: { i: number; left: number; y: number }[] = [];
  const chosen = points.find((p) => p.i === selected);
  if (chosen) {
    // Right of its node, else left, else below it (above when the stage ends first), centred and held inside the stage
    const { x, y, r, width: w } = chosen;
    const tall = chosen.height ?? CAPTION_HEIGHT;
    let left = x + r + CAPTION_GAP;
    let middle = y;
    if (left + w > width - LABEL_EDGE) left = x - r - CAPTION_GAP - w;
    // Neither side fits, or the node lies past the stage's right edge so its left side does not either
    if (left < LABEL_EDGE || left + w > width - LABEL_EDGE) {
      left = Math.max(LABEL_EDGE, Math.min(x - w / 2, width - LABEL_EDGE - w));
      const below = y + r + CAPTION_GAP;
      middle = below + tall <= height ? below + tall / 2 : y - r - CAPTION_GAP - tall / 2;
    }
    // The label layer clips: a node at the stage's top or foot keeps its caption inside
    middle = Math.min(Math.max(middle, tall / 2), height - tall / 2);
    taken.push([left, middle - tall / 2, left + w, middle + tall / 2]);
    placed.push({ i: chosen.i, left, y: middle });
  }
  points.forEach((p, k) => {
    if (p === chosen) return;
    const box = boxOf(p);
    if (box[0] < LABEL_EDGE || box[2] > width - LABEL_EDGE || box[1] < 0 || box[3] > height) return;
    const crosses = (b: number[]) => box[0] < b[2] && b[0] < box[2] && box[1] < b[3] && b[1] < box[3];
    if (taken.some(crosses)) return;
    if (points.slice(0, k).some((q) => crosses([q.x - q.r, q.y - q.r, q.x + q.r, q.y + q.r]))) return;
    taken.push(box);
    placed.push({ i: p.i, left: box[0], y: p.y });
  });
  return placed;
}
