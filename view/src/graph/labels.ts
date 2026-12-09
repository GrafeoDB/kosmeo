/** Where a node's label goes: right of the node, left of it, above or below it (centred), or hidden. */
export type LabelSide = "right" | "left" | "above" | "below" | "none";
type Side = Exclude<LabelSide, "none">;

/** Up to this many nodes, labels are placed without overlaps; above it Sigma's label grid picks them. */
export const PLACED_LABELS_MAX = 1000;
/**
 * Up to this many nodes, captions also go above and below and keep off the edges; past it, right or left as before.
 * Measured on 1440x856: 0.2 to 0.3 ms per placement at 48 nodes, 0.5 to 0.8 at 300, but 1.0 to 2.2 at 1,000.
 */
export const EDGE_AWARE_MAX = 300;
/** The gap between a node's edge and its label. */
export const LABEL_MARGIN = 6;
/** The label box height around the text, and the clear space kept around each label. */
export const LABEL_BOX = 14;
export const LABEL_GAP = 2;
/** The room kept between a label and the stage's side edges: a label that ends on the edge has its last glyph cut. */
export const LABEL_EDGE = 4;
/** The captions' size in px. */
export const LABEL_SIZE = 11;
/** The room Sigma keeps around the graph inside the stage, in px (its default): the renderer's, and a layout's frame. */
export const STAGE_PADDING = 30;
/**
 * The most pixels per layout unit natural framing draws: above the 2.6 the 34-node sample gets on a 1440px stage, so
 * mid-size graphs keep their size, while 3 to 5 nodes stop at 3 times their layout's size instead of filling the stage.
 */
export const NATURAL_SCALE = 3;

/**
 * Caption widths in px in the label font, measured on a canvas of their own, once per label: the renderer's measure,
 * and a layout's before the renderer has started.
 */
export function textMeasure(family: string, weight: string): (label: string) => number {
  const ctx = typeof document !== "undefined" ? document.createElement("canvas").getContext("2d") : null;
  if (ctx) ctx.font = `${weight} ${LABEL_SIZE}px ${family}`;
  const widths = new Map<string, number>();
  return (label) => {
    let w = widths.get(label);
    if (w === undefined) {
      w = Math.ceil(ctx ? ctx.measureText(label).width : label.length * LABEL_SIZE * 0.62);
      widths.set(label, w);
    }
    return w;
  };
}

/** The order labels are placed in: the larger nodes first, then the busier ones, then a stable order by id. */
export function byLabelPriority(a: LabelItem & { degree: number }, b: LabelItem & { degree: number }): number {
  return b.r - a.r || b.degree - a.degree || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0);
}

/** The label order with these nodes first (a lit path, or an app's match), each part in the default order. */
export function litFirst(lit: ReadonlySet<string> | null | undefined) {
  return (a: LabelItem & { degree: number }, b: LabelItem & { degree: number }): number =>
    (lit ? Number(lit.has(b.id)) - Number(lit.has(a.id)) : 0) || byLabelPriority(a, b);
}

/** A node on screen: its centre and radius, and the width of its label text, all in viewport pixels. */
export interface LabelItem {
  id: string;
  x: number;
  y: number;
  r: number;
  width: number;
  /** The sides to try, in order: when not given, right, left, above, then below (right then left past EDGE_AWARE_MAX). */
  sides?: readonly Side[];
  /** Keeps its caption where only node discs are in the way (a lit path's nodes): never where another caption is. */
  keep?: boolean;
}

export interface LabelFrame {
  /** The stage size: a label must fit inside it. */
  width: number;
  height: number;
  /** The label box height. */
  textHeight: number;
  /** The gap between the node's edge and its label. */
  margin: number;
  /** The clear space kept around every label. */
  gap: number;
  /**
   * Boxes no label may cover, such as the floating legend over the stage: [left, top, right, bottom] in viewport
   * pixels. A label that would takes the node's other side, or none.
   */
  obstacles?: [number, number, number, number][];
  /**
   * The edges as straight segments, [x1, y1, x2, y2] in viewport pixels: a soft block. A caption takes a side no edge
   * crosses when it has one, else the side it would take without them; it is never hidden for an edge. Looked at
   * only up to EDGE_AWARE_MAX items.
   */
  edges?: [number, number, number, number][];
}

type Box = [number, number, number, number];

const CELL = 64;

function hits(a: Box, b: Box): boolean {
  return a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];
}

/** A uniform grid of boxes, so each test looks at nearby boxes only. */
class Grid {
  private cells = new Map<number, { box: Box; owner: string }[]>();

  private *keys(box: Box): Generator<number> {
    const c0 = Math.floor(box[0] / CELL);
    const c1 = Math.floor(box[2] / CELL);
    const r0 = Math.floor(box[1] / CELL);
    const r1 = Math.floor(box[3] / CELL);
    for (let r = r0; r <= r1; r++) for (let c = c0; c <= c1; c++) yield r * 100003 + c;
  }

  add(box: Box, owner: string): void {
    for (const key of this.keys(box)) {
      const cell = this.cells.get(key);
      if (cell) cell.push({ box, owner });
      else this.cells.set(key, [{ box, owner }]);
    }
  }

  /** True when the box touches a box of another owner. */
  blocked(box: Box, owner: string): boolean {
    for (const key of this.keys(box)) {
      for (const other of this.cells.get(key) ?? []) {
        if (other.owner !== owner && hits(box, other.box)) return true;
      }
    }
    return false;
  }
}

/** Segments filed by every grid cell they pass through, so a box tests only the segments near it. */
class Segments {
  private cells = new Map<number, number[]>();
  private readonly segments: readonly (readonly [number, number, number, number])[];

  constructor(segments: readonly (readonly [number, number, number, number])[]) {
    this.segments = segments;
    segments.forEach(([x0, y0, x1, y1], i) => {
      // The cells along the line, in order (Amanatides and Woo's walk)
      let cx = Math.floor(x0 / CELL);
      let cy = Math.floor(y0 / CELL);
      const ex = Math.floor(x1 / CELL);
      const ey = Math.floor(y1 / CELL);
      const dx = x1 - x0;
      const dy = y1 - y0;
      const sx = Math.sign(dx);
      const sy = Math.sign(dy);
      const stepX = dx !== 0 ? CELL / Math.abs(dx) : Infinity;
      const stepY = dy !== 0 ? CELL / Math.abs(dy) : Infinity;
      let nextX = dx !== 0 ? ((sx > 0 ? cx + 1 : cx) * CELL - x0) / dx : Infinity;
      let nextY = dy !== 0 ? ((sy > 0 ? cy + 1 : cy) * CELL - y0) / dy : Infinity;
      for (let guard = 0; ; guard++) {
        const key = cy * 100003 + cx;
        const cell = this.cells.get(key);
        if (cell) cell.push(i);
        else this.cells.set(key, [i]);
        if ((cx === ex && cy === ey) || guard > 4096) break;
        if (nextX < nextY) {
          cx += sx;
          nextX += stepX;
        } else {
          cy += sy;
          nextY += stepY;
        }
      }
    });
  }

  /** True when a segment passes through the box (Liang and Barsky's clip). */
  crosses(box: Box): boolean {
    if (this.segments.length === 0) return false;
    const seen = new Set<number>();
    for (let r = Math.floor(box[1] / CELL); r <= Math.floor(box[3] / CELL); r++) {
      for (let c = Math.floor(box[0] / CELL); c <= Math.floor(box[2] / CELL); c++) {
        for (const i of this.cells.get(r * 100003 + c) ?? []) {
          if (seen.has(i)) continue;
          seen.add(i);
          if (clips(this.segments[i], box)) return true;
        }
      }
    }
    return false;
  }
}

function clips([x0, y0, x1, y1]: readonly [number, number, number, number], [left, top, right, bottom]: Box): boolean {
  const dx = x1 - x0;
  const dy = y1 - y0;
  let t0 = 0;
  let t1 = 1;
  for (const [p, q] of [
    [-dx, x0 - left],
    [dx, right - x0],
    [-dy, y0 - top],
    [dy, bottom - y0],
  ]) {
    if (p === 0) {
      if (q < 0) return false;
    } else {
      const t = q / p;
      if (p < 0) t0 = Math.max(t0, t);
      else t1 = Math.min(t1, t);
      if (t0 > t1) return false;
    }
  }
  return true;
}

const SIDES: readonly Side[] = ["right", "left", "above", "below"];
const BESIDE: readonly Side[] = ["right", "left"];

/** A label's box on one side of its node, as Sigma draws it: beside it at mid-height, or above or below it, centred. */
export function labelBox(n: LabelItem, side: Side, textHeight: number, margin: number): Box {
  const half = textHeight / 2;
  const reach = n.r + margin;
  if (side === "right") return [n.x + reach, n.y - half, n.x + reach + n.width, n.y + half];
  if (side === "left") return [n.x - reach - n.width, n.y - half, n.x - reach, n.y + half];
  const top = side === "above" ? n.y - reach - textHeight : n.y + reach;
  return [n.x - n.width / 2, top, n.x + n.width / 2, top + textHeight];
}

/**
 * Places labels so that none crosses a node or another label, and none leaves the stage. Items come in priority
 * order (the larger nodes first); each label goes on the first of its sides with room (right, else left, unless the
 * item says otherwise), else it is hidden.
 */
export function placeLabels(items: LabelItem[], frame: LabelFrame): Map<string, LabelSide> {
  const { width, height, textHeight, margin, gap, obstacles = [] } = frame;
  const small = items.length <= EDGE_AWARE_MAX;
  const edges = small ? (frame.edges ?? []) : [];
  const sidesOf = (n: LabelItem) => n.sides ?? (small ? SIDES : BESIDE);
  const nodes = new Grid();
  for (const n of items) nodes.add([n.x - n.r - gap, n.y - n.r - gap, n.x + n.r + gap, n.y + n.r + gap], n.id);
  // An obstacle has no node of its own, and blocks as a caption does: no label, kept or not, ever covers it
  const labels = new Grid();
  for (const box of obstacles) labels.add(box, "");
  const lines = new Segments(edges);
  const sides = new Map<string, LabelSide>();

  for (const n of items) {
    let side: LabelSide = "none";
    // A kept caption's first side on the stage that no other caption covers, for when node discs cover them all
    let kept: Side | null = null;
    // The first side with room that an edge crosses, for when edges cross every side with room
    let crossed: Side | null = null;
    for (const name of sidesOf(n)) {
      const box = labelBox(n, name, textHeight, margin);
      if (box[0] < LABEL_EDGE || box[1] < 0 || box[2] > width - LABEL_EDGE || box[3] > height) continue;
      const padded: Box = [box[0] - gap, box[1] - gap, box[2] + gap, box[3] + gap];
      if (labels.blocked(padded, n.id)) continue;
      if (nodes.blocked(padded, n.id)) {
        if (n.keep && kept === null) kept = name;
        continue;
      }
      if (lines.crosses(box)) {
        crossed ??= name;
        continue;
      }
      side = name;
      break;
    }
    if (side === "none") side = crossed ?? kept ?? "none";
    if (side !== "none") labels.add(labelBox(n, side, textHeight, margin), n.id);
    sides.set(n.id, side);
  }
  return sides;
}

/** The circle through the points, by least squares (Kåsa's fit); the mean where they lie on a line or are fewer than 3. */
function fitCircle(points: readonly { x: number; y: number }[]): { x: number; y: number } {
  const n = points.length;
  const mx = points.reduce((s, p) => s + p.x, 0) / Math.max(n, 1);
  const my = points.reduce((s, p) => s + p.y, 0) / Math.max(n, 1);
  if (n < 3) return { x: mx, y: my };
  // About the mean: x² + y² + Dx + Ey + F = 0, with F's equation the mean of zero once centred
  let xx = 0;
  let xy = 0;
  let yy = 0;
  let xz = 0;
  let yz = 0;
  for (const p of points) {
    const x = p.x - mx;
    const y = p.y - my;
    const z = x * x + y * y;
    xx += x * x;
    xy += x * y;
    yy += y * y;
    xz += x * z;
    yz += y * z;
  }
  const det = xx * yy - xy * xy;
  if (Math.abs(det) <= 1e-9 * (xx * yy || 1)) return { x: mx, y: my };
  const d = (-xz * yy + yz * xy) / det;
  const e = (-yz * xx + xz * xy) / det;
  return { x: mx - d / 2, y: my - e / 2 };
}

/**
 * The centre of the ring the nodes are drawn on: a circle fitted to all of them, then again to those within 2 % of the
 * median distance from it, until that set holds still: the nodes a circle layout lifted off the ring (kosmeo's
 * `circleLift`) pull the first fit their way, and drop out over the rounds.
 */
export function ringCentre(points: readonly { x: number; y: number }[]): { x: number; y: number } {
  let centre = fitCircle(points);
  // Which points the last fit took, as a mask: the same count can be other points
  let kept = "1".repeat(points.length);
  for (let round = 0; round < 4; round++) {
    const far = points.map((p) => Math.hypot(p.x - centre.x, p.y - centre.y));
    const median = [...far].sort((a, b) => a - b)[Math.floor(far.length / 2)] ?? 0;
    const on = far.map((f) => f <= median * 1.02);
    const ring = points.filter((_, i) => on[i]);
    const members = on.map((o) => (o ? "1" : "0")).join("");
    if (ring.length < 3 || members === kept) break;
    kept = members;
    centre = fitCircle(ring);
  }
  return centre;
}

/** How close the two axes of a node's outward direction count as a tie, as a share of the longer one. */
const RADIAL_TIE = 0.1;

/**
 * Each item with its sides in the order a ring's captions want them: away from the ring's centre first (by the
 * outward direction's longer axis, in screen pixels, y down), then its other outward side, then the opposite of that
 * one (along the ring); never towards the centre, so a caption with no room there is hidden.
 * A diagonal node, its axes within RADIAL_TIE of each other, keeps the outward side it had (`previous`), so a caption
 * doesn't flip between frames as the layout settles; without one it reads beside the node.
 */
export function radialSides<T extends LabelItem>(items: readonly T[], previous: (id: string) => string | undefined = () => undefined): T[] {
  const centre = ringCentre(items);
  return items.map((n) => {
    const dx = n.x - centre.x;
    const dy = n.y - centre.y;
    // A node on an axis (a rounding error off it) reads to the right and below, as a node off it would on that side
    const across: Side = dx < -1e-6 ? "left" : "right";
    const along: Side = dy < -1e-6 ? "above" : "below";
    const before = previous(n.id);
    const tie = Math.abs(Math.abs(dx) - Math.abs(dy)) <= RADIAL_TIE * Math.max(Math.abs(dx), Math.abs(dy));
    const acrossFirst = tie ? before !== along : Math.abs(dx) >= Math.abs(dy);
    const [first, second] = acrossFirst ? [across, along] : [along, across];
    // Never the side facing the centre: there a caption lies over the ring's edges, unreadable (seen at 1,000 nodes)
    return { ...n, sides: [first, second, opposite[second]] };
  });
}

const opposite: Record<Side, Side> = { right: "left", left: "right", above: "below", below: "above" };
