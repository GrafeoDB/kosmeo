/**
 * Layout quality: how readable a node placement is, as a number to minimise.
 * The force layout runs from several starts, keeps the lowest score, then
 * refinePlacement moves single nodes where that lowers it further.
 *
 * Counted, with straight edges between node centres:
 * - crossings: two edges that cross, not counting edges sharing a node
 * - nodeHits: an edge that passes through a node other than its own ends,
 *   which hides the node or makes the edge look like two
 * - nodeOverlaps: two nodes drawn on top of each other
 */

export interface PlacedNode {
  id: string;
  x: number;
  y: number;
  /** Drawn radius plus margin: an edge closer than this touches the node. */
  r: number;
}

export interface LayoutEdge {
  source: string;
  target: string;
}

export interface LayoutQuality {
  crossings: number;
  nodeHits: number;
  nodeOverlaps: number;
  /** Weighted total: an edge through a node is worse than a crossing, stacked nodes worse still. */
  score: number;
}

const NODE_HIT_WEIGHT = 3;
const NODE_OVERLAP_WEIGHT = 5;

type Point = { x: number; y: number };

export function layoutQuality(nodes: PlacedNode[], edges: LayoutEdge[]): LayoutQuality {
  const pos = new Map<string, Point>(nodes.map((n) => [n.id, n]));
  return measure(nodes, pos, drawnPairs(edges, pos));
}

/**
 * Move single nodes to spots around their neighbours while that lowers the
 * score. Nodes in `fixed` (pinned) stay put. Returns new node objects.
 */
export function refinePlacement(nodes: PlacedNode[], edges: LayoutEdge[], fixed: Set<string>, maxPasses = 3): PlacedNode[] {
  const ids = nodes.map((n) => n.id);
  const pos = new Map<string, Point>(nodes.map((n) => [n.id, { x: n.x, y: n.y }]));
  const pairs = drawnPairs(edges, pos);
  const neighbours = new Map<string, string[]>(ids.map((id) => [id, []]));
  for (const [s, t] of pairs) {
    neighbours.get(s)!.push(t);
    neighbours.get(t)!.push(s);
  }
  const lengths = pairs.map(([s, t]) => distance(pos.get(s)!, pos.get(t)!)).sort((a, b) => a - b);
  const typical = lengths.length > 0 ? lengths[Math.floor(lengths.length / 2)] : mean(nodes.map((n) => n.r)) * 6;

  let score = measure(nodes, pos, pairs).score;
  for (let pass = 0; pass < maxPasses && score > 0; pass++) {
    let improved = false;
    for (const id of ids) {
      if (fixed.has(id) || score === 0) continue;
      const original = pos.get(id)!;
      let best: Point | null = null;
      for (const candidate of candidatesFor(
        original,
        neighbours.get(id)!.map((n) => pos.get(n)!),
        typical,
      )) {
        pos.set(id, candidate);
        const s = measure(nodes, pos, pairs).score;
        if (s < score) {
          score = s;
          best = candidate;
        }
      }
      pos.set(id, best ?? original);
      if (best) improved = true;
    }
    if (!improved) break;
  }

  return nodes.map((n) => ({ ...n, ...pos.get(n.id)! }));
}

/**
 * Rotate the placement about its centre to the angle at which it fills a
 * `width` x `height` view best (largest fitting zoom). Rotation keeps every
 * distance, so the layout score is unchanged. Returns `nodes` itself when no
 * angle allows at least `minGain` times the current zoom.
 */
export function rotateToFit(nodes: PlacedNode[], width: number, height: number, minGain = 1.03): PlacedNode[] {
  if (nodes.length < 2) return nodes;
  const cx = mean(nodes.map((n) => n.x)),
    cy = mean(nodes.map((n) => n.y));
  const fitAt = (angle: number) => {
    const cos = Math.cos(angle),
      sin = Math.sin(angle);
    let x1 = Infinity,
      x2 = -Infinity,
      y1 = Infinity,
      y2 = -Infinity;
    for (const n of nodes) {
      const dx = n.x - cx,
        dy = n.y - cy;
      const x = dx * cos - dy * sin,
        y = dx * sin + dy * cos;
      x1 = Math.min(x1, x - n.r);
      x2 = Math.max(x2, x + n.r);
      y1 = Math.min(y1, y - n.r);
      y2 = Math.max(y2, y + n.r);
    }
    return Math.min(width / (x2 - x1), height / (y2 - y1));
  };

  let bestAngle = 0;
  const current = fitAt(0);
  let bestFit = current;
  for (let deg = 5; deg < 180; deg += 5) {
    const fit = fitAt((deg * Math.PI) / 180);
    if (fit > bestFit && fit > current * minGain) {
      bestFit = fit;
      bestAngle = (deg * Math.PI) / 180;
    }
  }
  if (bestAngle === 0) return nodes;

  const cos = Math.cos(bestAngle),
    sin = Math.sin(bestAngle);
  return nodes.map((n) => {
    const dx = n.x - cx,
      dy = n.y - cy;
    return { ...n, x: cx + dx * cos - dy * sin, y: cy + dx * sin + dy * cos };
  });
}

/**
 * Scale the placement down about its centre as far as it goes without a
 * worse score (no new edges through nodes, no stacked nodes) and with at
 * least `minEdgeGap` between the circles of joined nodes, so every edge stays
 * long enough to see. Node sizes stay the same, so the graph fits the view at
 * a larger zoom: bigger circles and names on screen. Returns `nodes` itself
 * when it cannot shrink.
 */
export function compactLayout(nodes: PlacedNode[], edges: LayoutEdge[], minEdgeGap: number): PlacedNode[] {
  if (nodes.length < 2) return nodes;
  const pos = new Map<string, Point>(nodes.map((n) => [n.id, n]));
  const pairs = drawnPairs(edges, pos);
  const radius = new Map(nodes.map((n) => [n.id, n.r]));
  const cx = mean(nodes.map((n) => n.x)),
    cy = mean(nodes.map((n) => n.y));
  const baseline = measure(nodes, pos, pairs).score;

  const scaled = (s: number) => new Map<string, Point>(nodes.map((n) => [n.id, { x: cx + (n.x - cx) * s, y: cy + (n.y - cy) * s }]));
  const fits = (s: number) => {
    const at = scaled(s);
    for (const [a, b] of pairs) {
      if (distance(at.get(a)!, at.get(b)!) - radius.get(a)! - radius.get(b)! < minEdgeGap) return false;
    }
    return measure(nodes, at, pairs).score <= baseline;
  };

  // Smallest scale that still fits, by bisection (shrinking only adds conflicts); a fifth is tried first, and a
  // layout that still fits there is searched below it.
  let lo = 0.2,
    hi = 1;
  if (fits(lo)) [lo, hi] = [0, lo];
  for (let i = 0; i < 12 && hi - lo > 0.005; i++) {
    const mid = (lo + hi) / 2;
    if (fits(mid)) hi = mid;
    else lo = mid;
  }
  if (hi >= 0.995) return nodes;
  const at = scaled(hi);
  return nodes.map((n) => ({ ...n, ...at.get(n.id)! }));
}

/**
 * Starting spots for `count` new neighbours of the node at `origin`: on a
 * circle of `radius`, spread across the widest gap between the directions
 * (`neighbourAngles`, radians) of the neighbours it already shows.
 */
export function bloomSeeds(origin: Point, neighbourAngles: number[], count: number, radius: number): Point[] {
  let start = 0;
  let span = 2 * Math.PI;
  if (neighbourAngles.length > 0) {
    const sorted = neighbourAngles.map((a) => ((a % (2 * Math.PI)) + 2 * Math.PI) % (2 * Math.PI)).sort((a, b) => a - b);
    span = -1;
    sorted.forEach((a, i) => {
      const next = i + 1 < sorted.length ? sorted[i + 1] : sorted[0] + 2 * Math.PI;
      if (next - a > span) {
        span = next - a;
        start = a;
      }
    });
  }
  return Array.from({ length: count }, (_, k) => {
    const angle = start + (span * (k + 1)) / (count + 1);
    return { x: origin.x + radius * Math.cos(angle), y: origin.y + radius * Math.sin(angle) };
  });
}

/** Rings around the neighbours' centre (or the node itself when it has none). */
function candidatesFor(at: Point, neighbours: Point[], typical: number): Point[] {
  const centre = neighbours.length > 0 ? { x: mean(neighbours.map((p) => p.x)), y: mean(neighbours.map((p) => p.y)) } : at;
  const out: Point[] = [];
  for (const r of [typical * 0.6, typical]) {
    for (let k = 0; k < 12; k++) {
      const a = (2 * Math.PI * k) / 12;
      out.push({ x: centre.x + r * Math.cos(a), y: centre.y + r * Math.sin(a) });
    }
  }
  return out;
}

/** Node pairs joined by at least one edge; parallel and reverse edges are drawn apart, so one each. */
function drawnPairs(edges: LayoutEdge[], pos: Map<string, Point>): [string, string][] {
  const seen = new Set<string>();
  const pairs: [string, string][] = [];
  for (const e of edges) {
    if (e.source === e.target || !pos.has(e.source) || !pos.has(e.target)) continue;
    const key = e.source < e.target ? `${e.source}\0${e.target}` : `${e.target}\0${e.source}`;
    if (seen.has(key)) continue;
    seen.add(key);
    pairs.push([e.source, e.target]);
  }
  return pairs;
}

/** Scores `nodes` (ids and radii) at the positions in `pos`. */
function measure(nodes: PlacedNode[], pos: Map<string, Point>, pairs: [string, string][]): LayoutQuality {
  let crossings = 0;
  for (let i = 0; i < pairs.length; i++) {
    const [ps, pt] = pairs[i];
    for (let j = i + 1; j < pairs.length; j++) {
      const [qs, qt] = pairs[j];
      if (ps === qs || ps === qt || pt === qs || pt === qt) continue;
      if (segmentsCross(pos.get(ps)!, pos.get(pt)!, pos.get(qs)!, pos.get(qt)!)) crossings++;
    }
  }

  let nodeHits = 0;
  for (const [s, t] of pairs) {
    const a = pos.get(s)!,
      b = pos.get(t)!;
    for (const n of nodes) {
      if (n.id === s || n.id === t) continue;
      if (distanceToSegment(pos.get(n.id)!, a, b) < n.r) nodeHits++;
    }
  }

  let nodeOverlaps = 0;
  for (let i = 0; i < nodes.length; i++) {
    for (let j = i + 1; j < nodes.length; j++) {
      const p = nodes[i],
        q = nodes[j];
      if (distance(pos.get(p.id)!, pos.get(q.id)!) < p.r + q.r) nodeOverlaps++;
    }
  }

  return {
    crossings,
    nodeHits,
    nodeOverlaps,
    score: crossings + NODE_HIT_WEIGHT * nodeHits + NODE_OVERLAP_WEIGHT * nodeOverlaps,
  };
}

function orientation(a: Point, b: Point, c: Point): number {
  return Math.sign((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x));
}

/** Proper crossing only: touching or collinear segments are left to nodeHits. */
function segmentsCross(a: Point, b: Point, c: Point, d: Point): boolean {
  return orientation(a, b, c) * orientation(a, b, d) < 0 && orientation(c, d, a) * orientation(c, d, b) < 0;
}

function distanceToSegment(p: Point, a: Point, b: Point): number {
  const dx = b.x - a.x,
    dy = b.y - a.y;
  const len2 = dx * dx + dy * dy;
  const t = len2 === 0 ? 0 : Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / len2));
  return Math.hypot(p.x - (a.x + t * dx), p.y - (a.y + t * dy));
}

function distance(a: Point, b: Point): number {
  return Math.hypot(a.x - b.x, a.y - b.y);
}

function mean(values: number[]): number {
  return values.reduce((sum, v) => sum + v, 0) / values.length;
}
