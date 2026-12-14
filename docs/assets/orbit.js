// @ts-check
// A 3D view on a 2D canvas: kosmeo's 3D positions turned about their centre and drawn orthographically, as the
// gallery's 3D tiles are (scripts/gallery.ts `oblique`). No dependencies, so kosmeo-view can take it over later.

/** @typedef {{ yaw: number, pitch: number, zoom: number }} View */

/** The gallery's view: turned 30 degrees about the vertical axis, then tilted 35 degrees to look down on it. */
export const VIEW = { yaw: (30 * Math.PI) / 180, pitch: (35 * Math.PI) / 180 };
const PITCH_MAX = (89 * Math.PI) / 180;

/**
 * The centre of the positions and the largest distance from it, so a turn never changes the drawing's size.
 * @param {Float32Array} pos x, y, z per node
 * @returns {{ c: [number, number, number], r: number }}
 */
export function sphere(pos) {
  const n = pos.length / 3, c = /** @type {[number, number, number]} */ ([0, 0, 0]);
  for (let i = 0; i < n; i++) for (let k = 0; k < 3; k++) c[k] += pos[i * 3 + k] / n;
  let r2 = 0;
  for (let i = 0; i < n; i++) {
    const a = pos[i * 3] - c[0], b = pos[i * 3 + 1] - c[1], d = pos[i * 3 + 2] - c[2];
    r2 = Math.max(r2, a * a + b * b + d * d);
  }
  return { c, r: Math.max(Math.sqrt(r2), 1e-9) };
}

/**
 * Screen x, y (CSS px, y down) and depth (0 far, 1 near) per node, into out: turned by yaw about the vertical axis,
 * then by pitch, centred in the width × height box with `pad` kept clear at zoom 1.
 * @param {Float32Array} pos x, y, z per node
 * @param {View} view
 * @param {{ c: [number, number, number], r: number, fill?: number }} s from sphere(pos) or fitAt; `fill` scales the drawing
 * @param {number} width
 * @param {number} height
 * @param {number} pad
 * @param {Float32Array} out 3 floats per node
 */
export function turn(pos, view, s, width, height, pad, out) {
  const cy = Math.cos(view.yaw), sy = Math.sin(view.yaw), cp = Math.cos(view.pitch), sp = Math.sin(view.pitch);
  const k = (view.zoom * (s.fill ?? 1) * Math.max(Math.min(width, height) / 2 - pad, 1)) / s.r;
  for (let i = 0; i < pos.length / 3; i++) {
    const a = pos[i * 3] - s.c[0], b = pos[i * 3 + 1] - s.c[1], c = pos[i * 3 + 2] - s.c[2];
    const x1 = a * cy + c * sy, z1 = -a * sy + c * cy;
    const y2 = b * cp - z1 * sp, z2 = b * sp + z1 * cp;
    out[i * 3] = width / 2 + x1 * k;
    out[i * 3 + 1] = height / 2 - y2 * k;
    out[i * 3 + 2] = (z2 / s.r + 1) / 2;
  }
  return out;
}

/**
 * sphere(pos) with the `fill` that makes the drawing span the box at `view` (zoom aside), so a layout first fills its
 * frame as a gallery tile does, then keeps that size while it turns.
 * @param {Float32Array} pos
 * @param {View} view
 * @param {number} width
 * @param {number} height
 * @param {number} pad
 */
export function fitAt(pos, view, width, height, pad) {
  const s = sphere(pos), out = turn(pos, { ...view, zoom: 1 }, s, width, height, pad, new Float32Array(pos.length));
  let dx = 0, dy = 0;
  for (let i = 0; i < out.length; i += 3) { dx = Math.max(dx, Math.abs(out[i] - width / 2)); dy = Math.max(dy, Math.abs(out[i + 1] - height / 2)); }
  const fill = Math.min(dx > 0 ? (width / 2 - pad) / dx : Infinity, dy > 0 ? (height / 2 - pad) / dy : Infinity);
  return { ...s, fill: Number.isFinite(fill) && fill > 0 ? fill : 1 };
}

/** The view turned by a drag of dx, dy CSS px; the tilt stops short of straight up or down. */
export const drag = (/** @type {View} */ v, /** @type {number} */ dx, /** @type {number} */ dy) => ({
  ...v, yaw: v.yaw + dx * 0.01, pitch: Math.max(-PITCH_MAX, Math.min(PITCH_MAX, v.pitch + dy * 0.01)),
});

/** The view zoomed by `factor`, kept between half and four times the fitted size. */
export const zoomBy = (/** @type {View} */ v, /** @type {number} */ factor) => ({ ...v, zoom: Math.max(0.5, Math.min(4, v.zoom * factor)) });
