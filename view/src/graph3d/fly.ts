// Fly mode's camera maths. The orbit target is the point ahead of the camera: looking turns it around the camera,
// moving carries both. `offset` is the target minus the camera; y is up.
import type { Point3 } from "./space.js";

/** Pitch stops this short of straight up or down: 85°, in radians. */
export const PITCH_MAX = (85 * Math.PI) / 180;
/** A held key crosses the graph's extent in this many seconds, whatever its scale. */
export const CROSS_SECONDS = 4;
/** Shift's speed-up. */
export const FAST = 3;
/** One wheel notch moves as far as a key held this long. */
export const NOTCH_SECONDS = 0.15;
/** Radians per pixel of mouse movement. */
export const LOOK_SPEED = 0.0025;
/**
 * One frame moves at most this many seconds of travel: the speed follows the wall clock, so a slow or throttled frame
 * rate (a background window's) still crosses the graph in CROSS_SECONDS; only a stall (a frame after a pause) is cut.
 */
export const STEP_MAX_SECONDS = 1;

export interface FlyKeys {
  forward: boolean;
  back: boolean;
  left: boolean;
  right: boolean;
  fast: boolean;
}

const clamp = (x: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, x));

/** `offset` turned by a mouse movement of dx, dy pixels: right turns right, up looks up; pitch clamped, length kept. */
export function look(offset: Point3, dx: number, dy: number): Point3 {
  const [x, y, z] = offset;
  const length = Math.hypot(x, y, z) || 1;
  const yaw = Math.atan2(x, z) - dx * LOOK_SPEED;
  const pitch = clamp(Math.asin(clamp(y / length, -1, 1)) - dy * LOOK_SPEED, -PITCH_MAX, PITCH_MAX);
  return [length * Math.cos(pitch) * Math.sin(yaw), length * Math.sin(pitch), length * Math.cos(pitch) * Math.cos(yaw)];
}

/**
 * How far the camera and its target move in `seconds` with these keys held: forward and back along the view, left and
 * right level; `extent` is the graph's size, so crossing it takes CROSS_SECONDS (a third of that with Shift).
 */
export function flyStep(offset: Point3, keys: FlyKeys, seconds: number, extent: number): Point3 {
  const ahead = Number(keys.forward) - Number(keys.back);
  const side = Number(keys.right) - Number(keys.left);
  if (ahead === 0 && side === 0) return [0, 0, 0];
  const length = Math.hypot(...offset) || 1;
  const f = offset.map((c) => c / length);
  // Right of the view, level (forward × up); never zero, as pitch stops short of vertical
  const level = Math.hypot(f[2], f[0]) || 1;
  const r = [-f[2] / level, 0, f[0] / level];
  const move = [0, 1, 2].map((d) => f[d] * ahead + r[d] * side);
  const along = Math.hypot(...move);
  const distance = (extent / CROSS_SECONDS) * (keys.fast ? FAST : 1) * seconds;
  return move.map((c) => (c / along) * distance) as Point3;
}
