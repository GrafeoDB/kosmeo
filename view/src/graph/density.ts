// How dense a drawn graph is, and what the views draw for it: fainter edges and smaller nodes where edges would drown
// the nodes. Pure, shared by the 2D and 3D views; each view measures its own screen.
import type { LayoutRan, LayoutStopped } from "./engine-run.js";

/** How the views adapt their drawing to the graph's density. Every field missing is "auto". */
export interface DensityLook {
  /** The edges' opacity: from the on-screen density ("auto"), 1 ("off"), or this value. */
  edgeAlpha?: "auto" | "off" | number;
  /** An edge between two nodes of one category takes that colour, half mixed into the edge grey ("auto": with 2 categories or more). */
  edgeTint?: "auto" | "off";
  /** The nodes' size factor: from how close the nodes sit on screen ("auto"), 1 ("off"), or this value. */
  nodeScale?: "auto" | "off" | number;
  /** The edges while the camera moves: hidden above EDGES_MOVING_MAX ("auto"), always shown or always hidden. */
  edgesOnMove?: "auto" | "show" | "hide";
  /** 3D only: fog in the background colour, so the far side of the graph reads as behind ("auto" on, or "off"). */
  depthCue?: "auto" | "off";
}

/** What a view draws now, as `drawing()` reports it. */
export interface Drawing {
  edgeAlpha: number;
  edgeTint: boolean;
  nodeScale: number;
  edgesOnMove: "shown" | "hidden";
  /** 3D only. */
  depthCue?: boolean;
  /** The measure auto went by: summed on-screen edge length (1px wide) over the stage area. */
  coverage: number;
  /** The median edge on screen, in px. */
  medianEdge: number;
  /** The median distance from a node to its nearest neighbour on screen, in px (capped: past it, nodes have room). */
  spacing: number;
  /** 3D only: the median sphere radius on screen at scale 1, in px, at the fitted view. */
  sphereRadius?: number;
  /** 3D only: the most auto may grow the spheres by (growCap). */
  growCap?: number;
  /** 3D only: the note shown when kosmeo refused the layout and the 3D force layout drew the graph instead. */
  fellBack?: string;
  /**
   * The layout time limit (`layoutCapMs`) ended kosmeo's run early: `fraction` is how far it got (0 to 1), and the
   * layout is finished and clean. Null for a layout that ran to its end, and before one is done.
   */
  stopped?: LayoutStopped | null;
  /** How the kosmeo run that drew this graph went (the `meter`'s facts); null before one has, and for a layout without kosmeo. */
  run?: LayoutRan | null;
}

/** The on-screen edge ink (coverage) auto aims for: above it, edges fade. */
export const INK_TARGET = 0.25;
/** The faintest edge auto draws. */
export const ALPHA_FLOOR = 0.05;
/** Auto's alpha moves in this many steps from the floor to 1 (even on a log scale), so a zoom repaints the edges only on a step change. */
export const ALPHA_STEPS = 8;
/** Auto shrinks nodes until a node's diameter is this share of the median spacing to its nearest neighbour. */
export const SPACING_SHARE = 0.8;
/** The smallest factor auto shrinks nodes by, and the smallest radius it draws, in px. */
export const SCALE_FLOOR = 0.3;
export const RADIUS_MIN_PX = 3;
/** The most auto grows a 3D node by, where the fitted view spreads the spheres apart on screen (2D nodes never grow). */
export const SCALE_3D_MAX = 2;
/** Above this many edges, auto hides the edges while the camera moves. */
export const EDGES_MOVING_MAX = 20_000;

const clamp = (x: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, x));

/** Auto's edge alpha for this coverage, on its steps. */
export function autoAlpha(coverage: number): number {
  if (!(coverage > INK_TARGET)) return 1;
  const raw = clamp(INK_TARGET / coverage, ALPHA_FLOOR, 1);
  // Steps even on a log scale, so the faint end is as fine as the strong one: FLOOR^(k / (STEPS - 1))
  const k = Math.round(((ALPHA_STEPS - 1) * Math.log(raw)) / Math.log(ALPHA_FLOOR));
  return +(ALPHA_FLOOR ** (k / (ALPHA_STEPS - 1))).toFixed(3);
}

/**
 * Auto's node factor: the one that makes the median diameter SPACING_SHARE of the median spacing, from SCALE_FLOOR up
 * to `max` (1 in 2D, where nodes only shrink; SCALE_3D_MAX in 3D), in 0.1 steps.
 */
export function autoScale(spacing: number, medianRadius: number, max = 1): number {
  if (!(medianRadius > 0) || !(spacing > 0)) return 1;
  return Math.round(clamp((SPACING_SHARE * spacing) / (2 * medianRadius), SCALE_FLOOR, max) * 10) / 10;
}

/**
 * The median distance from each point (flat, `dims` numbers each) to its nearest other point, each capped at `cap`:
 * found on a grid of `cap`-sized cells, so a point with no neighbour within `cap` counts as `cap`.
 */
export function spacingOf(points: Float64Array, cap: number, dims: 2 | 3 = 2): number {
  const n = points.length / dims;
  if (n < 2 || !(cap > 0)) return cap;
  // A cell's key: its coordinates hashed to a number (two cells sharing one only add candidates, measured exactly)
  const cells = new Map<number, number[]>();
  const keyOf = (c: number[]) => (c[0] * 73_856_093) ^ (c[1] * 19_349_663) ^ ((c[2] ?? 0) * 83_492_791);
  const cellOf = (i: number) => Array.from({ length: dims }, (_, d) => Math.floor(points[i * dims + d] / cap));
  for (let i = 0; i < n; i++) {
    const key = keyOf(cellOf(i));
    const list = cells.get(key);
    if (list) list.push(i);
    else cells.set(key, [i]);
  }
  // The cell's own and its neighbours' offsets: 9 in 2D, 27 in 3D
  const around =
    dims === 2
      ? [-1, 0, 1].flatMap((x) => [-1, 0, 1].map((y) => [x, y]))
      : [-1, 0, 1].flatMap((x) => [-1, 0, 1].flatMap((y) => [-1, 0, 1].map((z) => [x, y, z])));
  const nearest = new Float64Array(n);
  for (let i = 0; i < n; i++) {
    const cell = cellOf(i);
    let best = cap;
    for (const offset of around) {
      for (const j of cells.get(keyOf(cell.map((c, d) => c + offset[d]))) ?? []) {
        if (j === i) continue;
        let sum = 0;
        for (let d = 0; d < dims; d++) sum += (points[j * dims + d] - points[i * dims + d]) ** 2;
        best = Math.min(best, Math.sqrt(sum));
      }
    }
    nearest[i] = best;
  }
  return median(nearest);
}

/** The value a look field chose: auto's, 1 for "off", or the number given. */
export function chosen(field: "auto" | "off" | number | undefined, auto: () => number): number {
  return typeof field === "number" ? field : field === "off" ? 1 : auto();
}

/** Whether the edges hide while the camera moves. */
export function hideOnMove(field: DensityLook["edgesOnMove"], edges: number): boolean {
  return field === "hide" || ((field ?? "auto") === "auto" && edges > EDGES_MOVING_MAX);
}

/** In 3D, auto grows the spheres only up to this median radius on screen, in px: spheres drawn this large already read. */
export const MIN_SPHERE_PX = 4;
/** The most auto may grow the 3D spheres by: to MIN_SPHERE_PX from their median radius on screen at scale 1, from 1 (never grow) to SCALE_3D_MAX. */
export function growCap(medianRadius: number): number {
  return medianRadius > 0 ? clamp(MIN_SPHERE_PX / medianRadius, 1, SCALE_3D_MAX) : 1;
}

/** In 3D, the share of the drawn spheres that may overlap a neighbour past OVERLAP_SHARE: pairs that coincide in depth. */
export const OVERLAP_QUANTILE = 0.25;
/** In 3D, the most a sphere may cover a neighbour, as a share of the smaller one's diameter. */
export const OVERLAP_SHARE = 1 / 3;

/**
 * Auto's 3D node factor, from the spheres as drawn at scale 1 (flat x, y, radius on screen): the largest factor at
 * which all but OVERLAP_QUANTILE of them overlap no neighbour by more than OVERLAP_SHARE of the smaller diameter, from
 * SCALE_FLOOR up to `max`, in 0.1 steps. Two spheres far apart in depth can project onto one spot, which no factor
 * separates: those are the quantile left out.
 */
export function overlapScale(discs: Float64Array, max: number): number {
  const n = discs.length / 3;
  if (n < 2) return 1;
  let largest = 0;
  for (let i = 0; i < n; i++) largest = Math.max(largest, discs[i * 3 + 2]);
  if (!(largest > 0)) return 1;
  // Past this distance two spheres stay apart at `max`: cells of that size, each sphere against its own and the 8 around
  const cell = 2 * largest * max;
  const grid = new Map<number, number[]>();
  const keyOf = (x: number, y: number) => (x * 73_856_093) ^ (y * 19_349_663);
  for (let i = 0; i < n; i++) {
    const key = keyOf(Math.floor(discs[i * 3] / cell), Math.floor(discs[i * 3 + 1] / cell));
    const list = grid.get(key);
    if (list) list.push(i);
    else grid.set(key, [i]);
  }
  const allowed = new Float64Array(n);
  for (let i = 0; i < n; i++) {
    const [x, y, r] = [discs[i * 3], discs[i * 3 + 1], discs[i * 3 + 2]];
    const [cx, cy] = [Math.floor(x / cell), Math.floor(y / cell)];
    let best = max;
    for (let dx = -1; dx <= 1; dx++) {
      for (let dy = -1; dy <= 1; dy++) {
        for (const j of grid.get(keyOf(cx + dx, cy + dy)) ?? []) {
          if (j === i) continue;
          const s = discs[j * 3 + 2];
          // At factor f the cover is f(r + s) - d; it stays within OVERLAP_SHARE of 2f·min(r, s) while f <= d / room
          const room = r + s - 2 * OVERLAP_SHARE * Math.min(r, s);
          best = Math.min(best, Math.hypot(x - discs[j * 3], y - discs[j * 3 + 1]) / room);
        }
      }
    }
    allowed[i] = best;
  }
  allowed.sort();
  return Math.round(clamp(allowed[Math.floor((n - 1) * OVERLAP_QUANTILE)], SCALE_FLOOR, max) * 10) / 10;
}

/** The median of the values (sorts them in place); 0 for none. */
export function median(values: number[] | Float64Array): number {
  if (values.length === 0) return 0;
  values.sort((a, b) => a - b);
  return values[values.length >> 1];
}

/** The summed length of the segments (flat x0, y0, x1, y1), each cut to the stage, and the median on-screen one. */
export function inkOf(segments: Float64Array, width: number, height: number): { coverage: number; medianEdge: number } {
  const n = segments.length / 4;
  const lengths = new Float64Array(n);
  let sum = 0;
  let k = 0;
  for (let i = 0; i < n; i++) {
    const length = clipped(segments[i * 4], segments[i * 4 + 1], segments[i * 4 + 2], segments[i * 4 + 3], width, height);
    if (length > 0) {
      lengths[k++] = length;
      sum += length;
    }
  }
  return { coverage: width * height > 0 ? sum / (width * height) : 0, medianEdge: median(lengths.subarray(0, k)) };
}

/** The length of the segment inside [0, width] × [0, height] (Liang–Barsky). */
function clipped(x0: number, y0: number, x1: number, y1: number, width: number, height: number): number {
  const dx = x1 - x0;
  const dy = y1 - y0;
  let t0 = 0;
  let t1 = 1;
  for (const [p, q] of [
    [-dx, x0],
    [dx, width - x0],
    [-dy, y0],
    [dy, height - y0],
  ]) {
    if (p === 0) {
      if (q < 0) return 0;
      continue;
    }
    const t = q / p;
    if (p < 0) t0 = Math.max(t0, t);
    else t1 = Math.min(t1, t);
    if (t0 > t1) return 0;
  }
  return (t1 - t0) * Math.hypot(dx, dy);
}
