import { describe, expect, it } from "vitest";
import { autoLinkDistance, fitDistance, toPositions } from "../../src/graph3d/space.js";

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
