import { describe, expect, it } from "vitest";
import { byLabelPriority, EDGE_AWARE_MAX, litFirst, placeLabels, radialSides, ringCentre, type LabelItem, type LabelSide } from "../../src/graph/labels.js";

const frame = { width: 400, height: 300, textHeight: 14, margin: 6, gap: 2 };

type Box = [number, number, number, number];

function labelBox(n: LabelItem, side: LabelSide): Box | null {
  if (side === "none") return null;
  if (side === "right" || side === "left") {
    const x0 = side === "right" ? n.x + n.r + frame.margin : n.x - n.r - frame.margin - n.width;
    return [x0, n.y - 7, x0 + n.width, n.y + 7];
  }
  const top = side === "above" ? n.y - n.r - frame.margin - 14 : n.y + n.r + frame.margin;
  return [n.x - n.width / 2, top, n.x + n.width / 2, top + 14];
}

const overlaps = (a: Box, b: Box) => a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];

describe("placeLabels", () => {
  it("keeps a label clear of the stage's side edges: one that would end on the edge goes left", () => {
    // Right of the node the label would end at 398 of 400 (a cut last glyph); the left is free
    const sides = placeLabels([{ id: "a", x: 326, y: 100, r: 6, width: 60 }], frame);
    expect(sides.get("a")).toBe("left");
    // At the left edge the same, with its right side taken by a node: the left would start at 2px, so it goes above
    const left = placeLabels(
      [
        { id: "b", x: 74, y: 100, r: 6, width: 60 },
        { id: "c", x: 110, y: 100, r: 6, width: 0 },
      ],
      frame,
    );
    expect(left.get("b")).toBe("above");
  });

  it("puts a free label right of its node", () => {
    const sides = placeLabels([{ id: "a", x: 100, y: 100, r: 6, width: 60 }], frame);
    expect(sides.get("a")).toBe("right");
  });

  it("moves a label left when the right side is taken by a node, and hides it when all four are", () => {
    const items: LabelItem[] = [
      { id: "big", x: 200, y: 100, r: 9, width: 40 },
      { id: "a", x: 160, y: 100, r: 6, width: 60 },
      { id: "b", x: 100, y: 200, r: 6, width: 60 },
      { id: "c", x: 130, y: 200, r: 6, width: 60 },
    ];
    const sides = placeLabels(items, frame);
    expect(sides.get("big")).toBe("right");
    expect(sides.get("a")).toBe("left");
    // b comes first: c's node blocks its right side, so it goes left; c's right side is free
    expect(sides.get("c")).toBe("right");
    expect(sides.get("b")).toBe("left");
    const crowded = placeLabels(
      [
        { id: "l", x: 20, y: 50, r: 6, width: 60 },
        { id: "m", x: 50, y: 50, r: 6, width: 60 },
        { id: "n", x: 80, y: 50, r: 6, width: 60 },
        { id: "o", x: 50, y: 20, r: 6, width: 0 },
        { id: "p", x: 50, y: 80, r: 6, width: 0 },
      ],
      frame,
    );
    // m has a node on each of its four sides within reach of its label
    expect(crowded.get("m")).toBe("none");
  });

  it("keeps labels inside the stage", () => {
    const sides = placeLabels([{ id: "edge", x: 380, y: 100, r: 6, width: 60 }], frame);
    expect(sides.get("edge")).toBe("left");
    const tight = placeLabels([{ id: "narrow", x: 40, y: 100, r: 6, width: 400 }], frame);
    expect(tight.get("narrow")).toBe("none");
  });

  it("never lets a label cross a node or another label", () => {
    let seed = 7;
    const rand = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
    const items: LabelItem[] = Array.from({ length: 60 }, (_, i) => ({
      id: `n${i}`,
      x: rand() * 400,
      y: rand() * 300,
      r: 5 + rand() * 6,
      width: 30 + rand() * 80,
    }));
    const sides = placeLabels(items, frame);
    const boxes = items.map((n) => labelBox(n, sides.get(n.id)!));
    expect(boxes.filter(Boolean).length).toBeGreaterThan(10);
    boxes.forEach((box, i) => {
      if (!box) return;
      expect(box[0] >= 0 && box[1] >= 0 && box[2] <= 400 && box[3] <= 300).toBe(true);
      boxes.forEach((other, j) => {
        if (other && j !== i) expect(overlaps(box, other)).toBe(false);
      });
      items.forEach((n, j) => {
        if (j !== i) expect(overlaps(box, [n.x - n.r, n.y - n.r, n.x + n.r, n.y + n.r])).toBe(false);
      });
    });
  });
});

describe("placeLabels and the floating legend", () => {
  it("never puts a label over an obstacle such as the legend: it takes another side", () => {
    const frame = { width: 400, height: 300, textHeight: 12, margin: 4, gap: 2 };
    // A node right of the legend whose right side is taken by a neighbour: its left label would cover the legend
    const legend: [number, number, number, number] = [12, 200, 162, 290];
    const items = [
      { id: "near", x: 200, y: 240, r: 6, width: 50 },
      { id: "neighbour", x: 236, y: 240, r: 6, width: 30 },
    ];
    expect(placeLabels(items, frame).get("near")).toBe("left");
    expect(placeLabels(items, { ...frame, obstacles: [legend] }).get("near")).toBe("above");
  });
});

/** `n` nodes on a ring of `radius` around (cx, cy), the first at 3 o'clock, going clockwise on screen (y down). */
function ring(n: number, cx: number, cy: number, radius: number, width = 30): LabelItem[] {
  return Array.from({ length: n }, (_, i) => {
    const a = (i / n) * 2 * Math.PI;
    return { id: `n${i}`, x: cx + radius * Math.cos(a), y: cy + radius * Math.sin(a), r: 6, width };
  });
}

describe("captions on a ring", () => {
  it("try the side away from the ring's centre first and never the side towards it, on each of the four arcs", () => {
    const sides = new Map(radialSides(ring(8, 200, 150, 100)).map((n) => [n.id, n.sides]));
    expect(sides.get("n0")).toEqual(["right", "below", "above"]);
    expect(sides.get("n2")).toEqual(["below", "right", "left"]);
    expect(sides.get("n4")).toEqual(["left", "below", "above"]);
    expect(sides.get("n6")).toEqual(["above", "right", "left"]);
  });

  it("pick a diagonal node's side by its longer axis, and on a tie keep the side it had", () => {
    const items = ring(8, 200, 150, 100);
    // Nearer the horizontal than the diagonal: beside the node first
    const off = { ...items[1], id: "off", x: 200 + 100 * Math.cos(0.6), y: 150 + 100 * Math.sin(0.6) };
    expect(radialSides([...items, off]).at(-1)!.sides).toEqual(["right", "below", "above"]);
    // n1 sits at 45 degrees, down and right: beside it without a previous side, below it when it was below
    expect(radialSides(items)[1].sides).toEqual(["right", "below", "above"]);
    expect(radialSides(items, (id) => (id === "n1" ? "below" : undefined))[1].sides).toEqual(["below", "right", "left"]);
    expect(radialSides(items, (id) => (id === "n1" ? "right" : undefined))[1].sides).toEqual(["right", "below", "above"]);
  });

  it("find the ring's own centre when some nodes were lifted off it", () => {
    const items = ring(12, 200, 150, 100);
    // Three neighbours lifted 15 px out, as kosmeo's circleLift moves nodes an edge skims
    for (const n of items.slice(0, 3)) {
      const a = Math.atan2(n.y - 150, n.x - 200);
      n.x += 15 * Math.cos(a);
      n.y += 15 * Math.sin(a);
    }
    const mean = { x: items.reduce((s, n) => s + n.x, 0) / 12, y: items.reduce((s, n) => s + n.y, 0) / 12 };
    expect(Math.hypot(mean.x - 200, mean.y - 150)).toBeGreaterThan(2);
    const centre = ringCentre(items);
    expect(centre.x).toBeCloseTo(200, 6);
    expect(centre.y).toBeCloseTo(150, 6);
  });

  it("fall back to the next side when the outward one has no room", () => {
    // The ring's top at y 20: no room above it inside the stage, so its caption goes beside it; the bottom one has room
    const sides = placeLabels(radialSides(ring(8, 200, 120, 100)), frame);
    expect(sides.get("n6")).toBe("right");
    expect(sides.get("n2")).toBe("below");
    expect(sides.get("n0")).toBe("right");
    expect(sides.get("n4")).toBe("left");
  });
});

describe("captions on a lit path", () => {
  // Two nodes on the stage's left edge whose captions would cover each other: the larger keeps its own by default
  const big = { id: "hub", x: 20, y: 100, r: 10, width: 80, degree: 9 };
  const small = { id: "step", x: 30, y: 114, r: 2, width: 80, degree: 1 };

  it("by default the larger node keeps its caption and the small one loses it", () => {
    const sides = placeLabels([big, small].sort(byLabelPriority), frame);
    expect([sides.get("hub"), sides.get("step")]).toEqual(["right", "none"]);
  });

  it("a node on the path places its caption first, so the crowded neighbour gives way", () => {
    const sides = placeLabels([big, small].sort(litFirst(new Set(["step"]))), frame);
    expect([sides.get("hub"), sides.get("step")]).toEqual(["none", "right"]);
  });

  it("a path node boxed in by node discs still keeps its caption, clear of the other captions; another node there loses it", () => {
    // A node with a disc on each of its four sides, close enough to cover any caption
    const crowd = [
      { id: "left", x: 150, y: 100, r: 6, width: 30, degree: 1 },
      { id: "right", x: 250, y: 100, r: 6, width: 30, degree: 1 },
      { id: "up", x: 200, y: 70, r: 6, width: 30, degree: 1 },
      { id: "down", x: 200, y: 130, r: 6, width: 30, degree: 1 },
    ];
    const boxed = { id: "mid", x: 200, y: 100, r: 3, width: 60, degree: 1 };
    const plain = placeLabels([...crowd, boxed].sort(byLabelPriority), frame);
    expect(plain.get("mid")).toBe("none");
    const kept = placeLabels([...crowd, { ...boxed, keep: true }].sort(litFirst(new Set(["mid"]))), frame);
    expect(kept.get("mid")).toBe("right");
    // The neighbours' captions don't cover it: the right one loses both its sides to the kept caption's box
    const mid = labelBox(boxed, "right")!;
    for (const n of crowd) {
      const box = labelBox(n, kept.get(n.id) ?? "none");
      if (!box) continue;
      expect(box[0] < mid[2] && mid[0] < box[2] && box[1] < mid[3] && mid[1] < box[3], `${n.id} ${kept.get(n.id)}`).toBe(false);
    }
    expect(kept.get("right")).not.toMatch(/^(left|right)$/);
  });

  it("a path node boxed in by node discs never puts its caption under a badge", () => {
    const crowd = [
      { id: "left", x: 150, y: 100, r: 6, width: 30, degree: 1 },
      { id: "right", x: 250, y: 100, r: 6, width: 30, degree: 1 },
      { id: "up", x: 200, y: 70, r: 6, width: 30, degree: 1 },
      { id: "down", x: 200, y: 130, r: 6, width: 30, degree: 1 },
    ];
    const boxed = { id: "mid", x: 200, y: 100, r: 3, width: 60, degree: 1, keep: true };
    // A path badge over the right of the node, where its caption would go
    const badge: [number, number, number, number] = [210, 95, 240, 105];
    const sides = placeLabels([...crowd, boxed].sort(litFirst(new Set(["mid"]))), { ...frame, obstacles: [badge] });
    expect(sides.get("mid")).toBe("left");
  });

  it("without a path the order is the default one", () => {
    expect([small, big].sort(litFirst(null)).map((n) => n.id)).toEqual(["hub", "step"]);
  });
});

describe("captions off the edges", () => {
  type Segment = [number, number, number, number];
  // Does a segment cross a box? Sampled finely: these tests' segments are long and straight
  const crosses = (b: Box, [x0, y0, x1, y1]: Segment) =>
    Array.from({ length: 401 }, (_, i) => i / 400).some((t) => {
      const x = x0 + (x1 - x0) * t;
      const y = y0 + (y1 - y0) * t;
      return x > b[0] && x < b[2] && y > b[1] && y < b[3];
    });

  it("a straight chain's captions leave the line its edges draw", () => {
    const chain: LabelItem[] = [
      { id: "Richard", x: 80, y: 150, r: 4, width: 42 },
      { id: "Jared", x: 160, y: 150, r: 4, width: 35 },
      { id: "Pied Piper", x: 240, y: 150, r: 4, width: 63 },
      { id: "Dinesh", x: 320, y: 150, r: 4, width: 42 },
    ];
    const edges: Segment[] = chain.slice(1).map((n, i) => [chain[i].x, chain[i].y, n.x, n.y]);
    const sides = placeLabels(chain, { ...frame, edges });
    for (const n of chain) {
      const box = labelBox(n, sides.get(n.id)!);
      expect(box, n.id).not.toBeNull();
      expect(
        edges.some((e) => crosses(box!, e)),
        `${n.id} on ${sides.get(n.id)}`,
      ).toBe(false);
    }
  });

  // The chain with nodes enough to fill a view of `total`: the rest sit in a corner, uncaptioned, away from it
  const crowdTo = (chain: LabelItem[], total: number): LabelItem[] => [
    ...chain,
    ...Array.from({ length: total - chain.length }, (_, i) => ({ id: `far${i}`, x: 390, y: 290, r: 0, width: 0 })),
  ];
  const line: LabelItem[] = [
    { id: "Richard", x: 80, y: 150, r: 4, width: 42 },
    { id: "Jared", x: 160, y: 150, r: 4, width: 35 },
    { id: "Pied Piper", x: 240, y: 150, r: 4, width: 63 },
    { id: "Dinesh", x: 320, y: 150, r: 4, width: 42 },
  ];
  const lineEdges: Segment[] = line.slice(1).map((n, i) => [line[i].x, line[i].y, n.x, n.y]);

  it(`up to ${EDGE_AWARE_MAX} nodes the chain's captions still leave the line`, () => {
    const sides = placeLabels(crowdTo(line, EDGE_AWARE_MAX), { ...frame, edges: lineEdges });
    expect(line.map((n) => sides.get(n.id))).toEqual(["left", "above", "above", "right"]);
  });

  it(`past ${EDGE_AWARE_MAX} nodes the placement is 0.3.1's: right or left, edges not looked at`, () => {
    const items = crowdTo(line, EDGE_AWARE_MAX + 1);
    const sides = placeLabels(items, { ...frame, edges: lineEdges });
    const before = placeLabels(
      items.map((n) => ({ ...n, sides: ["right", "left"] as const })),
      frame,
    );
    expect(sides).toEqual(before);
    expect(sides.get("Jared")).toBe("right");
  });

  it("a node whose four sides all cross edges keeps its caption on today's side", () => {
    const hub: LabelItem = { id: "hub", x: 200, y: 150, r: 4, width: 40 };
    const edges: Segment[] = [
      [200, 150, 320, 150],
      [200, 150, 80, 150],
      [200, 150, 200, 40],
      [200, 150, 200, 260],
    ];
    expect(placeLabels([hub], { ...frame, edges }).get("hub")).toBe("right");
  });

  it("a caption with no room left or right of its node goes above it", () => {
    const n: LabelItem = { id: "n", x: 200, y: 150, r: 4, width: 40 };
    const discs: LabelItem[] = [
      { id: "east", x: 240, y: 150, r: 8, width: 0 },
      { id: "west", x: 160, y: 150, r: 8, width: 0 },
    ];
    expect(placeLabels([n, ...discs], frame).get("n")).toBe("above");
  });
});
