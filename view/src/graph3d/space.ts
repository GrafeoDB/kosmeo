// The 3D view's units: points, the link length kosmeo lays out at, the spheres' radius and the camera's fit distance.
// Pure math (no three.js, no DOM), so the tests run it in Node.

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
