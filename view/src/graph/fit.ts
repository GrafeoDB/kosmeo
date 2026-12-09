import type { CameraState, Coordinates } from "sigma/types";
import {
  byLabelPriority,
  LABEL_BOX,
  LABEL_EDGE,
  LABEL_GAP,
  LABEL_MARGIN,
  labelBox,
  placeLabels,
  radialSides,
  type LabelItem,
  type LabelSide,
} from "./labels.js";

/** A rectangle in the stage's own pixels (viewport coordinates). */
export interface Rect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/**
 * A float over the stage and the corner it hangs from: the legend from the bottom left, the app's tools from the top
 * right. The fit cuts away from that corner, wherever a drawer has lifted the float to.
 */
export interface Float extends Rect {
  edge: "top" | "bottom";
  side: "left" | "right";
}

/** What the fit needs from the renderer: the stage size, the drawn nodes and Sigma's coordinate conversions. */
export interface FitView {
  /** The stage's size. */
  width: number;
  height: number;
  /** What a drawer covers at the stage's bottom, in pixels: nothing is fitted under it (default 0). */
  cover?: number;
  /**
   * Each node's centre in framed graph coordinates, its drawn radius in pixels, and its caption's text width in pixels
   * (at any zoom); with its id and degree, which order the captions as the label placement does.
   */
  /** `side`: the side the renderer last drew the caption on, which a diagonal node on a ring keeps (radialSides). */
  nodes: { x: number; y: number; size: number; caption?: number; id?: string; degree?: number; side?: string }[];
  /** The graph is drawn on a ring: captions take their sides as the renderer gives them there (radialSides). */
  radial?: boolean;
  framedToViewport(point: Coordinates, camera: CameraState): Coordinates;
  viewportToFramed(point: Coordinates, camera: CameraState): Coordinates;
}

/**
 * The places the fit can put the graph: the stage above a drawer inside `pad`, each float (grown by its gap) splitting
 * every place it covers in two, one cut across (away from the edge it hangs from) and one cut along (beside it). The
 * sides keep at least the placement's clearance, so a caption the fit makes room for never ends on the edge.
 */
function fitTargets(width: number, visible: number, pad: number, clears: Float[]): Rect[] {
  const side = Math.max(pad, LABEL_EDGE);
  let targets: Rect[] = [{ left: side, top: pad, right: width - side, bottom: visible - pad }];
  for (const c of clears) {
    targets = targets.flatMap((t) => {
      if (!overlaps(t, c)) return [t];
      return [
        c.edge === "top" ? { ...t, top: Math.max(t.top, c.bottom) } : { ...t, bottom: Math.min(t.bottom, c.top) },
        c.side === "left" ? { ...t, left: Math.max(t.left, c.right) } : { ...t, right: Math.min(t.right, c.left) },
      ];
    });
  }
  return targets;
}

/**
 * The box a layout fills before it runs: the stage above a drawer, inside Sigma's own padding. The legend and the
 * tools are left out on purpose: the fit keeps the drawn graph clear of them, while a layout shaped to the room beside
 * a tall legend would take the legend's shape.
 */
export function fitFrame(width: number, height: number, cover: number, pad: number): [number, number] | null {
  const [box] = fitTargets(width, Math.max(0, height - cover), pad, []);
  const w = box.right - box.left;
  const h = box.bottom - box.top;
  return w > 0 && h > 0 ? [w, h] : null;
}

/** Sigma's own fit: the whole graph in the stage, at ratio 1. */
export const DEFAULT_CAMERA: CameraState = { x: 0.5, y: 0.5, ratio: 1, angle: 0 };

/** The room kept between a node and a float. */
const GAP = 8;

const overlaps = (a: Rect, b: Rect) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;

/**
 * A node at Sigma's own fit: its centre and radius in stage pixels, and the caption room the fit keeps on one side;
 * `forced` when that side is past the stage's edge or under a float, where only a smaller zoom makes room.
 */
type Placed = { x: number; y: number; r: number; w: number; h: number; side: Exclude<LabelSide, "none">; forced?: boolean };

/** The room a caption takes on a side of its node: beside it, the gap and the text at a box's height; above or below it, centred, the text's width and the gap and a box. */
const roomOn = (side: Placed["side"], width: number) =>
  side === "right" || side === "left" ? { w: LABEL_MARGIN + width, h: LABEL_BOX } : { w: width, h: LABEL_MARGIN + LABEL_BOX };

/**
 * The graph keeps at least this share of the size it has without captions. Forced caption rooms are given up first,
 * the widest first; when even the free ones would shrink it further, it is fitted without captions, and the placement
 * hides what does not fit, as it hides a crowded caption.
 */
const MIN_CAPTION_SCALE = 0.85;
/** The sides the fit makes caption room on, outside a ring. */
const BESIDE = ["right", "left"] as const;

/**
 * The side of its node each caption needs room on: the label placement itself (`placeLabels`, in its order) run at
 * Sigma's own fit, on the stage above the drawer and clear of the floats. A caption it hides for want of room inside
 * the stage gets forced room on the side past the edge or under a float, which only a smaller zoom makes: the right,
 * else the left. One it hides only because other nodes and captions crowd it keeps no room, as a refit would not
 * free it.
 */
function captionSides(view: FitView, placed: Placed[], visible: number, floats: Rect[]): Placed[] {
  const texts = view.nodes.map((n) => n.caption ?? 0);
  const items = placed
    .map((n, i) => ({ id: view.nodes[i].id ?? String(i), x: n.x, y: n.y, r: n.r, width: texts[i], degree: view.nodes[i].degree ?? 0, index: i }))
    .filter((item) => item.width > 0)
    .sort(byLabelPriority);
  // The frame GraphView gives the placement: the whole stage, with the drawer's band an obstacle like the floats, so
  // a caption keeps the same gap from the drawer in both
  const blocks: Rect[] = [...floats, ...(visible < view.height ? [{ left: 0, top: visible, right: view.width, bottom: view.height }] : [])];
  const obstacles = blocks.map((f): [number, number, number, number] => [f.left, f.top, f.right, f.bottom]);
  // A ring's captions take the same sides as the renderer gives them
  const drawn = new Map(items.map((item) => [item.id, view.nodes[item.index].side]));
  // Elsewhere the fit makes room beside a node, as before above and below were sides: the renderer takes those only
  // where neither beside has room, so the framing doesn't change with them
  const ordered: ((typeof items)[number] & Pick<LabelItem, "sides">)[] = view.radial
    ? radialSides(items, (id) => drawn.get(id))
    : items.map((item) => ({ ...item, sides: BESIDE }));
  const sides = placeLabels(ordered, { width: view.width, height: view.height, textHeight: LABEL_BOX, margin: LABEL_MARGIN, gap: LABEL_GAP, obstacles });
  const inside = (b: Rect) =>
    b.left >= LABEL_EDGE &&
    b.top >= 0 &&
    b.right <= view.width - LABEL_EDGE &&
    b.bottom <= view.height &&
    !blocks.some((f) => overlaps({ left: b.left - LABEL_GAP, top: b.top - LABEL_GAP, right: b.right + LABEL_GAP, bottom: b.bottom + LABEL_GAP }, f));
  const out = placed.map((n) => ({ ...n, w: 0, h: 0 }));
  for (const item of ordered) {
    const n = placed[item.index];
    // The room on the caption's side; the fit's targets keep the edge clearance (at least LABEL_EDGE)
    const side = sides.get(item.id);
    if (side && side !== "none") {
      out[item.index] = { ...n, ...roomOn(side, item.width), side };
      continue;
    }
    // The caption's own box on each of its sides, as the placement draws it (the edge clearance is checked by inside):
    // the first one past the edge or under a float gets forced room
    for (const name of item.sides ?? (["right", "left"] as const)) {
      const [left, top, right, bottom] = labelBox(item, name, LABEL_BOX, LABEL_MARGIN);
      if (inside({ left, top, right, bottom })) continue;
      out[item.index] = { ...n, ...roomOn(name, item.width), side: name, forced: true };
      break;
    }
  }
  return out;
}

/**
 * The graph's extent with its positions and node sizes scaled by `s` (a zoom to ratio 1/s, before a pan), and its
 * captions at their own size: a caption keeps its pixels at any zoom.
 */
function extent(nodes: Placed[], s: number): Rect {
  let left = Infinity;
  let top = Infinity;
  let right = -Infinity;
  let bottom = -Infinity;
  for (const n of nodes) {
    if (n.side === "right" || n.side === "left") {
      left = Math.min(left, s * (n.x - n.r) - (n.side === "left" ? n.w : 0));
      right = Math.max(right, s * (n.x + n.r) + (n.side === "left" ? 0 : n.w));
      top = Math.min(top, s * (n.y - n.r), s * n.y - n.h / 2);
      bottom = Math.max(bottom, s * (n.y + n.r), s * n.y + n.h / 2);
    } else {
      left = Math.min(left, s * (n.x - n.r), s * n.x - n.w / 2);
      right = Math.max(right, s * (n.x + n.r), s * n.x + n.w / 2);
      top = Math.min(top, s * (n.y - n.r) - (n.side === "above" ? n.h : 0));
      bottom = Math.max(bottom, s * (n.y + n.r) + (n.side === "below" ? n.h : 0));
    }
  }
  return { left, top, right, bottom };
}

/**
 * The largest scale (at most 1) at which the graph fits a target. The extent's width and height grow convexly with the
 * scale, so the scales that fit run from 0 up to the answer, which a bisection finds; without captions it is the plain
 * ratio of the sizes.
 */
function fitScale(nodes: Placed[], target: Rect): number {
  const fits = (s: number) => {
    const e = extent(nodes, s);
    return e.right - e.left <= target.right - target.left && e.bottom - e.top <= target.bottom - target.top;
  };
  if (fits(1)) return 1;
  if (!fits(0)) return 0;
  let low = 0;
  let high = 1;
  for (let i = 0; i < 30; i++) {
    const mid = (low + high) / 2;
    if (fits(mid)) low = mid;
    else high = mid;
  }
  return low;
}

/**
 * The camera that fits the graph, captions included, and keeps it clear of the floats over the stage (the legend, the
 * app's tools). Sigma fits the nodes to the whole stage; when that puts a node or its caption under a float, or a
 * caption past the stage's edge, the graph is fitted into the largest area of the stage that leaves every float out,
 * each cut away from the float on its side of the stage (above or below it, or beside it). Otherwise it is Sigma's own
 * fit.
 */
export function fitCamera(view: FitView, floats: Float[]): CameraState {
  if (view.nodes.length === 0 || view.width <= 0 || view.height <= 0) return DEFAULT_CAMERA;
  // What shows: the stage above a drawer
  const visible = Math.max(0, view.height - (view.cover ?? 0));
  const clears = floats.map((f) => ({ ...f, left: f.left - GAP, top: f.top - GAP, right: f.right + GAP, bottom: f.bottom + GAP }));
  const bare: Placed[] = view.nodes.map((n) => {
    const p = view.framedToViewport({ x: n.x, y: n.y }, DEFAULT_CAMERA);
    return { x: p.x, y: p.y, r: n.size, w: 0, h: 0, side: "right" as const };
  });
  // A graph with no width or no height (one node, every node at one point, one row or one column): above a drawer it
  // is centred in what shows, as 0.3.1 drew it in the middle, with caption room only for a caption that fits neither
  // side there (below)
  // Loops, not a spread: a spread of a large graph's coordinates overflows the call stack in some engines
  let minX = Infinity;
  let maxX = -Infinity;
  let minY = Infinity;
  let maxY = -Infinity;
  for (const n of bare) {
    minX = Math.min(minX, n.x);
    maxX = Math.max(maxX, n.x);
    minY = Math.min(minY, n.y);
    maxY = Math.max(maxY, n.y);
  }
  const flat = maxX - minX < 1 || maxY - minY < 1;
  const centred = flat && visible < view.height;
  const captioned = view.nodes.some((n) => (n.caption ?? 0) > 0);
  const placed = captioned ? captionSides(view, bare, visible, floats) : bare;
  const out = (b: Rect) => b.left < 0 || b.top < 0 || b.right > view.width || b.bottom > visible;
  // A forced room needs a smaller zoom by definition: the placement refuses it at Sigma's fit
  const needsRoom = (graph: Placed[]) =>
    graph.some((n) => {
      if (n.forced && n.w > 0) return true;
      const b = extent([n], 1);
      return out(b) || clears.some((c) => overlaps(b, c));
    });
  // Nothing out of the stage or under a float, and no caption that needs a smaller zoom: Sigma's own fit
  if (!centred && !needsRoom(placed)) return DEFAULT_CAMERA;

  // Sigma's own padding on the whole stage: the room its fit leaves around the nodes, without their captions; kept on
  // every side, above a drawer too
  const nodes = extent(bare, 1);
  // The places the graph can go, from the stage with Sigma's own padding: each float splits every place it covers in
  // two, one cut across (above or below it, away from the edge it hangs from) and one cut along (beside it). With the
  // legend alone these are above it and beside it
  // On a short visible stage (under about 250px, a drawer over most of it or a small view) the padding takes at most a
  // tenth of what shows, so the graph keeps the rest
  const pad = Math.max(0, Math.min(nodes.left, nodes.top, view.width - nodes.right, view.height - nodes.bottom, visible / 10));
  const side = Math.max(pad, LABEL_EDGE);
  const targets = fitTargets(view.width, visible, pad, clears);
  /** The largest scale over the targets, and its target; on a tie, the first (the cut across). */
  const bestFit = (graph: Placed[]) => {
    const scales = targets.map((t) => fitScale(graph, t));
    const best = scales.reduce((b, s, i) => (s > scales[b] ? i : b), 0);
    return { s: scales[best], target: targets[best] };
  };
  let shown = placed;
  let fit = bestFit(placed);
  if (centred) {
    // In the middle of what shows, as long as no node lands under a float there and the placement then has room for
    // every caption; else as any graph, with caption room under the 85% rule and clear of the floats
    const whole = targets.length === 1 ? targets[0] : { left: side, top: pad, right: view.width - side, bottom: visible - pad };
    const s = fitScale(bare, whole);
    const e = extent(bare, s);
    const dx = (whole.left + whole.right) / 2 - (e.left + e.right) / 2;
    const dy = (whole.top + whole.bottom) / 2 - (e.top + e.bottom) / 2;
    const moved = bare.map((n) => ({ ...n, x: s * n.x + dx, y: s * n.y + dy, r: s * n.r }));
    const covered = moved.some((n) => clears.some((c) => overlaps({ left: n.x - n.r, top: n.y - n.r, right: n.x + n.r, bottom: n.y + n.r }, c)));
    const roomy = !captioned || !captionSides(view, moved, visible, floats).some((n) => n.forced);
    if (s > 0 && !covered && roomy) {
      shown = bare;
      fit = { s, target: whole };
    }
  }
  const bareFit = bestFit(bare);
  const floor = MIN_CAPTION_SCALE * bareFit.s;
  if (fit.s < floor) {
    // Giving up forced rooms only raises the scale: the fewest that reach the floor, found by bisection, widest first
    const forced = placed
      .map((n, i) => (n.forced ? i : -1))
      .filter((i) => i >= 0)
      .sort((a, b) => placed[b].w - placed[a].w || a - b);
    const without = (k: number) => {
      const gone = new Set(forced.slice(0, k));
      return placed.map((n, i) => (gone.has(i) ? { ...n, w: 0, h: 0 } : n));
    };
    if (forced.length > 0 && bestFit(without(forced.length)).s >= floor) {
      let low = 1;
      let high = forced.length;
      while (low < high) {
        const mid = (low + high) >> 1;
        if (bestFit(without(mid)).s >= floor) high = mid;
        else low = mid + 1;
      }
      shown = without(low);
      fit = bestFit(shown);
      // Every forced room gone and nothing else out: Sigma's own fit shows the rest
      if (!needsRoom(shown)) return DEFAULT_CAMERA;
    } else {
      // Even the captions that fit at Sigma's own fit would shrink the graph past the floor: fit it without captions
      shown = bare;
      fit = bareFit;
      if (!needsRoom(bare)) return DEFAULT_CAMERA;
    }
  }
  const { s, target } = fit;
  if (s <= 0) return DEFAULT_CAMERA;
  return cameraOn(view, s, target, extent(shown, s));
}

/**
 * The camera for a viewBox: Sigma frames the whole box on the stage (`box`, its rect there in pixels). When that puts
 * it under a float, the whole box, its aspect kept, shrinks into the largest room the floats leave clear, as an SVG
 * with that viewBox in a smaller frame: nothing cropped, nothing stretched. Clear of every float and of a drawer's band, it
 * is Sigma's frame.
 */
export function fitBox(view: Pick<FitView, "width" | "height" | "cover" | "viewportToFramed">, box: Rect, floats: Float[]): CameraState {
  const w = box.right - box.left;
  const h = box.bottom - box.top;
  if (w <= 0 || h <= 0 || view.width <= 0 || view.height <= 0) return DEFAULT_CAMERA;
  const clears = floats.map((f) => ({ ...f, left: f.left - GAP, top: f.top - GAP, right: f.right + GAP, bottom: f.bottom + GAP }));
  const visible = Math.max(0, view.height - (view.cover ?? 0));
  // A drawer over the stage's foot covers the box as a float does
  if (box.bottom <= visible && !clears.some((c) => overlaps(box, c))) return DEFAULT_CAMERA;
  // Sigma's padding around the box, as fitCamera keeps it around the nodes
  const pad = Math.max(0, Math.min(box.left, box.top, view.width - box.right, view.height - box.bottom, visible / 10));
  let best = { s: 0, target: null as Rect | null };
  for (const t of fitTargets(view.width, visible, pad, clears)) {
    // Never larger than Sigma's frame: only the room shrinks
    const s = Math.min(1, (t.right - t.left) / w, (t.bottom - t.top) / h);
    if (s > best.s) best = { s, target: t };
  }
  if (!best.target) return DEFAULT_CAMERA;
  const { s, target } = best;
  return cameraOn(view, s, target, { left: s * box.left, top: s * box.top, right: s * box.right, bottom: s * box.bottom });
}

/** The camera at ratio 1/s that centres `e` (an extent at Sigma's fit, scaled by s) on `target`. */
function cameraOn(view: Pick<FitView, "width" | "height" | "viewportToFramed">, s: number, target: Rect, e: Rect): CameraState {
  // At ratio 1/s a point at Sigma's fit (A) shows at s * A plus a pan; the pan centres the extent on the target. With
  // A the stage's middle: centred on its framed point P, the spot it must show at displays u, so the camera moves by
  // P - u
  const a = { x: view.width / 2, y: view.height / 2 };
  const aim = {
    x: s * a.x + (target.left + target.right) / 2 - (e.left + e.right) / 2,
    y: s * a.y + (target.top + target.bottom) / 2 - (e.top + e.bottom) / 2,
  };
  const ratio = 1 / s;
  const p = view.viewportToFramed(a, DEFAULT_CAMERA);
  const u = view.viewportToFramed(aim, { x: p.x, y: p.y, ratio, angle: 0 });
  return { x: 2 * p.x - u.x, y: 2 * p.y - u.y, ratio, angle: 0 };
}

/**
 * The camera that moves a framed-graph point to a viewport point, at the same ratio: a pan, no zoom. Centred on P,
 * the target shows u, so the camera moves by P - u.
 */
export function panTo(view: Pick<FitView, "viewportToFramed">, camera: CameraState, point: Coordinates, target: Coordinates): CameraState {
  const u = view.viewportToFramed(target, { ...camera, x: point.x, y: point.y });
  return { ...camera, x: 2 * point.x - u.x, y: 2 * point.y - u.y };
}

/**
 * Where a node drawn at `point` with radius `radius` (stage pixels) must go to be in full view. Null when it already
 * is: wholly inside the stage and clear of the overlays (the floating legend, zoom and view controls). Otherwise it
 * moves as little as possible to `margin` inside the stage, or to the middle when that place is under an overlay, or
 * when the middle is covered too, to the nearest spot just past an overlay that is clear of them all.
 */
export function revealTarget(point: Coordinates, radius: number, width: number, height: number, overlays: Rect[], margin = 24): Coordinates | null {
  const clear = (p: Coordinates) =>
    !overlays.some((o) => overlaps({ left: p.x - radius - GAP, top: p.y - radius - GAP, right: p.x + radius + GAP, bottom: p.y + radius + GAP }, o));
  const clamp = (v: number, low: number, high: number) => (low > high ? (low + high) / 2 : Math.min(Math.max(v, low), high));
  const near = {
    x: clamp(point.x, margin + radius, width - margin - radius),
    y: clamp(point.y, margin + radius, height - margin - radius),
  };
  const inside = point.x - radius >= 0 && point.x + radius <= width && point.y - radius >= 0 && point.y + radius <= height;
  if (inside && clear(point)) return null;
  if (clear(near)) return near;
  const middle = { x: width / 2, y: height / 2 };
  if (clear(middle)) return middle;
  // The middle is covered too: the nearest spot just past an overlay's side that is inside the margin and clear of all
  const pad = radius + GAP;
  const within = (p: Coordinates) => p.x >= margin + radius && p.x <= width - margin - radius && p.y >= margin + radius && p.y <= height - margin - radius;
  const spots = overlays
    .flatMap((o) => [
      { x: near.x, y: o.top - pad },
      { x: near.x, y: o.bottom + pad },
      { x: o.left - pad, y: near.y },
      { x: o.right + pad, y: near.y },
    ])
    .filter((p) => within(p) && clear(p));
  const distance = (p: Coordinates) => Math.hypot(p.x - near.x, p.y - near.y);
  return spots.reduce<Coordinates | null>((best, p) => (best === null || distance(p) < distance(best) ? p : best), null) ?? middle;
}
