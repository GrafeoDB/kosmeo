import { describe, expect, it } from "vitest";
import { autoLinkDistance, captionPlaces, fitBand, fitDistance, toPositions } from "../../src/graph3d/space.js";

describe("fitDistance", () => {
  it("stands far enough back to see a cloud of the given radius", () => {
    const points = [
      { x: 10, y: 0, z: 0 },
      { x: -10, y: 0, z: 0 },
    ];
    const d = fitDistance(points, { x: 0, y: 0, z: 0 }, 50, 1);
    expect(d).toBeGreaterThan(10 / Math.sin((25 * Math.PI) / 180));
    // A narrow canvas needs more room than a wide one
    expect(fitDistance(points, { x: 0, y: 0, z: 0 }, 50, 0.5)).toBeGreaterThan(d);
  });
});

describe("fitBand", () => {
  // Fly and Fit at the bottom right, and a line at the bottom left
  const buttons = (w: number, h: number) => ({ left: w - 110, top: h - 50, right: w });
  const line = (h: number) => ({ left: 0, top: h - 50, right: 240 });

  it("is the whole stage, or what the floats along the top leave", () => {
    expect(fitBand(800, 600, 0, [])).toEqual({ share: 1, lowered: 0 });
    const under = fitBand(800, 600, 60, []);
    expect(under.share).toBeCloseTo(0.9, 9);
    expect(under.lowered).toBeCloseTo(0.05, 9);
    // Floats over more than two thirds of the stage leave it the lowest third, under them
    const short = fitBand(800, 300, 280, []);
    expect(short.share).toBeCloseTo(1 / 3, 9);
    expect(short.lowered).toBeCloseTo(1 / 3, 9);
  });

  it("leaves the foot to the buttons only where the fitted circle would touch them", () => {
    // On a wide stage and a tall one the circle stays out of the corners
    expect(fitBand(1440, 800, 0, [buttons(1440, 800), line(800)])).toEqual({ share: 1, lowered: 0 });
    expect(fitBand(390, 800, 0, [buttons(390, 800), line(800)])).toEqual({ share: 1, lowered: 0 });
    // On a square one it would reach them: it moves up, above the stage's middle
    const square = fitBand(400, 400, 0, [buttons(400, 400)]);
    expect(square.share).toBeCloseTo(350 / 400, 9);
    expect(square.lowered).toBeCloseTo(-25 / 400, 9);
  });

  it("keeps a third of a short stage, clear of the top first", () => {
    const { share, lowered } = fitBand(150, 150, 90, [buttons(150, 150)]);
    expect(share).toBeCloseTo(1 / 3, 9);
    expect(lowered).toBeCloseTo((90 + 25) / 150 - 1 / 2, 9);
  });
});

describe("autoLinkDistance and toPositions", () => {
  it("grows the link length with the cube root of the node count, between 8 and 60", () => {
    expect(autoLinkDistance(1)).toBe(12);
    expect(autoLinkDistance(0)).toBe(12);
    expect(autoLinkDistance(1_000)).toBe(60);
  });

  it("reads 3 floats per node, by id", () => {
    expect([...toPositions([{ id: "a" }, { id: "b" }], [1, 2, 3, 4, 5, 6])]).toEqual([
      ["a", [1, 2, 3]],
      ["b", [4, 5, 6]],
    ]);
  });
});

describe("captionPlaces", () => {
  // A 200 by 100 stage; each point is a node seen at (x, y) with radius r, its caption `width` wide
  const at = (i: number, x: number, y: number, width = 40) => ({ i, x, y, r: 2, width });

  it("puts each caption right of its node", () => {
    expect(captionPlaces([at(0, 20, 50)], 200, 100, [])).toEqual([{ i: 0, left: 26, y: 50 }]);
  });

  it("drops a caption that would leave the stage when its node is not selected", () => {
    expect(captionPlaces([at(0, 180, 50)], 200, 100, [])).toEqual([]);
  });

  it("draws the selected caption left of its node when the right has no room", () => {
    expect(captionPlaces([at(0, 180, 50)], 200, 100, [0])).toEqual([{ i: 0, left: 134, y: 50 }]);
  });

  it("puts a selected caption too wide for either side below its node, clear of its disc", () => {
    const wide = { ...at(0, 100, 40, 192), height: 28 };
    const [placed] = captionPlaces([wide], 200, 100, [0]);
    expect(placed).toEqual({ i: 0, left: 4, y: 60 });
    // Its box against the node's disc, 98 to 102 across and 38 to 42 down
    expect(placed.y - 14).toBeGreaterThan(42);
  });

  it("puts it above its node when there is no room below", () => {
    expect(captionPlaces([{ ...at(0, 100, 80, 192), height: 28 }], 200, 100, [0])).toEqual([{ i: 0, left: 4, y: 60 }]);
  });

  it("centres a caption below its node, held inside the stage", () => {
    expect(captionPlaces([at(0, 190, 50, 190)], 200, 100, [0])).toEqual([{ i: 0, left: 6, y: 63 }]);
  });

  it("holds a selected caption inside the stage when its node is past the right edge", () => {
    const [placed] = captionPlaces([at(0, 500, 50)], 200, 100, [0]);
    expect(placed.left).toBeGreaterThanOrEqual(4);
    expect(placed.left + 40).toBeLessThanOrEqual(196);
  });

  it("holds a selected caption beside a node at the stage's top or foot inside the stage", () => {
    expect(captionPlaces([at(0, 20, 2)], 200, 100, [0])).toEqual([{ i: 0, left: 26, y: 7 }]);
    expect(captionPlaces([at(0, 20, 99)], 200, 100, [0])).toEqual([{ i: 0, left: 26, y: 93 }]);
  });

  it("gives a selected caption wrapped to more lines the room of all its lines", () => {
    const chosen = { ...at(0, 20, 50, 100), height: 28 };
    expect(captionPlaces([chosen, at(1, 60, 66)], 200, 100, [0])).toEqual([{ i: 0, left: 26, y: 50 }]);
    expect(captionPlaces([at(0, 20, 50, 100), at(1, 60, 66)], 200, 100, [0])).toHaveLength(2);
  });

  it("places the selected caption first, so a nearer one it would cross gives way", () => {
    const near = at(0, 20, 50);
    const chosen = at(1, 30, 52);
    expect(captionPlaces([near, chosen], 200, 100, [1])).toEqual([{ i: 1, left: 36, y: 52 }]);
  });

  it("moves the selected caption to the first side that covers no node: right, left, below, above", () => {
    const chosen = at(0, 100, 50);
    const [right, left, below, above] = [at(1, 120, 50, 0), at(2, 80, 50, 0), at(3, 100, 63, 0), at(4, 100, 37, 0)];
    const place = (...others: (typeof chosen)[]) => captionPlaces([...others, chosen], 200, 100, [0]).find((p) => p.i === 0);
    expect(place()).toEqual({ i: 0, left: 106, y: 50 });
    expect(place(right)).toEqual({ i: 0, left: 54, y: 50 });
    expect(place(right, left)).toEqual({ i: 0, left: 80, y: 63 });
    expect(place(right, left, below)).toEqual({ i: 0, left: 80, y: 37 });
    // All four covered: the one that covers least, here the left one, whose node is the smallest
    expect(place(right, { ...left, r: 1 }, below, above)).toEqual({ i: 0, left: 54, y: 50 });
    // A node behind it counts as one in front does
    expect(captionPlaces([chosen, right], 200, 100, [0])[0]).toEqual({ i: 0, left: 54, y: 50 });
  });

  it("draws every forced caption, the first in the order first, the next clear of it", () => {
    const [a, b] = [at(0, 100, 50), at(1, 100, 60)];
    expect(captionPlaces([a, b], 200, 100, [1, 0])).toEqual([
      { i: 1, left: 106, y: 60 },
      { i: 0, left: 54, y: 50 },
    ]);
  });

  it("a point without a caption is only kept clear of", () => {
    expect(captionPlaces([at(0, 20, 50), { i: 1, x: 100, y: 50, r: 2 }], 200, 100, [])).toEqual([{ i: 0, left: 26, y: 50 }]);
  });

  it("leaves out a caption a nearer node stands in front of", () => {
    expect(captionPlaces([at(0, 30, 50), at(1, 20, 50, 10)], 200, 100, [])).toEqual([{ i: 0, left: 36, y: 50 }]);
  });
});
