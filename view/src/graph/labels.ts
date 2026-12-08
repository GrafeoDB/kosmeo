/** Where a node's label goes: right of the node, left of it, above or below it (centred), or hidden. */
export type LabelSide = "right" | "left" | "above" | "below" | "none";
type Side = Exclude<LabelSide, "none">;

/** Up to this many nodes, labels are placed without overlaps; above it Sigma's label grid picks them. */
export const PLACED_LABELS_MAX = 1000;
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
  /** The sides to try, in order: right then left when not given. */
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

const SIDES: readonly Side[] = ["right", "left"];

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
  const nodes = new Grid();
  for (const n of items) nodes.add([n.x - n.r - gap, n.y - n.r - gap, n.x + n.r + gap, n.y + n.r + gap], n.id);
  // An obstacle has no node of its own, and blocks as a caption does: no label, kept or not, ever covers it
  const labels = new Grid();
  for (const box of obstacles) labels.add(box, "");
  const sides = new Map<string, LabelSide>();

  for (const n of items) {
    let side: LabelSide = "none";
    // A kept caption's first side on the stage that no other caption covers, for when node discs cover them all
    let kept: Side | null = null;
    for (const name of n.sides ?? SIDES) {
      const box = labelBox(n, name, textHeight, margin);
      if (box[0] < LABEL_EDGE || box[1] < 0 || box[2] > width - LABEL_EDGE || box[3] > height) continue;
      const padded: Box = [box[0] - gap, box[1] - gap, box[2] + gap, box[3] + gap];
      if (labels.blocked(padded, n.id)) continue;
      if (nodes.blocked(padded, n.id)) {
        if (n.keep && kept === null) kept = name;
        continue;
      }
      side = name;
      break;
    }
    if (side === "none" && kept !== null) side = kept;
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
