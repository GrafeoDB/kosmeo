/**
 * Picking nodes in the 3D view by pointer position. A finger tap has no hover before it, so selection works from
 * where the press was released, and the spheres are small for a finger, so the nearest one within a radius counts.
 */

export interface ScreenPoint {
  id: string;
  /** Viewport position in CSS pixels */
  x: number;
  y: number;
}

/** Pointer travel (CSS px) between press and release that still counts as a tap, not an orbit drag. */
export const TAP_SLOP = 6;

/** Pick radius (CSS px) around a node's centre, by pointer type. */
export const PICK_RADIUS = { mouse: 12, touch: 28 } as const;

export function isTap(down: { x: number; y: number }, up: { x: number; y: number }, slop = TAP_SLOP): boolean {
  return Math.hypot(up.x - down.x, up.y - down.y) <= slop;
}

/** The id of the point nearest to (x, y) within `radius` pixels, or null. */
export function pickNearest(points: Iterable<ScreenPoint>, x: number, y: number, radius: number): string | null {
  let best: string | null = null;
  let bestDistance = radius;
  for (const p of points) {
    const d = Math.hypot(p.x - x, p.y - y);
    if (d <= bestDistance) {
      bestDistance = d;
      best = p.id;
    }
  }
  return best;
}
