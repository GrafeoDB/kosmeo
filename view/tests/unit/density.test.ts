import { describe, expect, it } from "vitest";
import {
  ALPHA_FLOOR,
  autoAlpha,
  autoScale,
  chosen,
  EDGES_MOVING_MAX,
  growCap,
  hideOnMove,
  inkOf,
  INK_TARGET,
  MIN_SPHERE_PX,
  overlapScale,
  RADIUS_MIN_PX,
  SCALE_3D_MAX,
  SCALE_FLOOR,
  spacingOf,
} from "../../src/graph/density.js";

describe("auto's edge alpha", () => {
  it("leaves a sparse graph at 1 and fades a dense one, never under the floor", () => {
    expect(autoAlpha(0)).toBe(1);
    expect(autoAlpha(INK_TARGET)).toBe(1);
    expect(autoAlpha(INK_TARGET * 2)).toBeLessThan(0.6);
    expect(autoAlpha(INK_TARGET * 2)).toBeGreaterThan(0.4);
    expect(autoAlpha(1000)).toBe(ALPHA_FLOOR);
  });

  it("moves in steps, so a small zoom changes nothing", () => {
    expect(autoAlpha(INK_TARGET * 2)).toBe(autoAlpha(INK_TARGET * 2.05));
    expect(new Set([1.1, 1.5, 2, 3, 4, 6, 8, 100].map((k) => autoAlpha(INK_TARGET * k))).size).toBeLessThanOrEqual(8);
  });
});

describe("auto's node scale", () => {
  it("shrinks nodes only when their diameter passes 80% of the spacing, to the floor at most", () => {
    expect(autoScale(20, 8)).toBe(1);
    expect(autoScale(40, 8)).toBe(1);
    expect(autoScale(10, 8)).toBe(0.5);
    expect(autoScale(1, 8)).toBe(SCALE_FLOOR);
    expect(autoScale(0, 8)).toBe(1);
    expect(RADIUS_MIN_PX).toBeGreaterThan(2);
  });

  it("spacingOf: the median distance to the nearest neighbour, capped", () => {
    // Three points 3 apart in a row, and one far off: nearest 3, 3, 3 and the cap
    expect(spacingOf(Float64Array.from([0, 0, 3, 0, 6, 0, 500, 500]), 20)).toBe(3);
    expect(spacingOf(Float64Array.from([0, 0, 100, 0]), 20)).toBe(20);
    expect(spacingOf(Float64Array.from([0, 0]), 20)).toBe(20);
  });

  it("grows 3D nodes, up to the 3D cap, where their spacing leaves room", () => {
    expect(autoScale(20, 8, SCALE_3D_MAX)).toBe(1);
    expect(autoScale(40, 8, SCALE_3D_MAX)).toBe(2);
    expect(autoScale(10_000, 8, SCALE_3D_MAX)).toBe(2);
    expect(autoScale(10, 8, SCALE_3D_MAX)).toBe(0.5);
  });

  it("growCap: spheres grow only up to MIN_SPHERE_PX, at most to SCALE_3D_MAX, and readable ones never", () => {
    expect(growCap(MIN_SPHERE_PX * 5)).toBe(1);
    expect(growCap(MIN_SPHERE_PX / 1.5)).toBeCloseTo(1.5);
    expect(growCap(MIN_SPHERE_PX / 10)).toBe(SCALE_3D_MAX);
    expect(growCap(0)).toBe(1);
  });

  it("overlapScale: the largest 3D factor at which spheres cover a neighbour by a third at most, up to the cap", () => {
    // A row of radius-10 discs 40 apart: at f the cover is 20f - 40, a third of 20f at f = 3, so the cap of 2 holds
    const row = (gap: number, n = 12) => Float64Array.from({ length: n * 3 }, (_, k) => (k % 3 === 0 ? (k / 3) * gap : k % 3 === 1 ? 0 : 10));
    expect(overlapScale(row(40), SCALE_3D_MAX)).toBe(2);
    // 20 apart: f(20) - 20 <= (20/3)f gives f <= 1.5
    expect(overlapScale(row(20), SCALE_3D_MAX)).toBe(1.5);
    // 4 apart: down to the floor
    expect(overlapScale(row(4), SCALE_3D_MAX)).toBe(SCALE_FLOOR);
    // One pair on one spot (two spheres in line with the camera) among 30 spread out: left out by the quantile
    const spread = row(40, 30);
    spread[3] = 0.5;
    expect(overlapScale(spread, SCALE_3D_MAX)).toBe(2);
    expect(overlapScale(Float64Array.from([0, 0, 10]), SCALE_3D_MAX)).toBe(1);
  });

  it("spacingOf in 3D: the nearest neighbour across all three axes", () => {
    // Two points 2 apart along z, one far: nearest 2, 2 and the cap
    expect(spacingOf(Float64Array.from([0, 0, 0, 0, 0, 2, 90, 90, 90]), 10, 3)).toBe(2);
    expect(spacingOf(Float64Array.from([0, 0, 0, 0, 0, 9]), 10, 3)).toBe(9);
  });
});

describe("the look fields", () => {
  it("chosen: auto's value, 1 for off, or the number", () => {
    expect(chosen(undefined, () => 0.4)).toBe(0.4);
    expect(chosen("auto", () => 0.4)).toBe(0.4);
    expect(chosen("off", () => 0.4)).toBe(1);
    expect(chosen(0.3, () => 0.4)).toBe(0.3);
  });

  it("hides edges on a move above the threshold, or as asked", () => {
    expect(hideOnMove(undefined, EDGES_MOVING_MAX)).toBe(false);
    expect(hideOnMove("auto", EDGES_MOVING_MAX + 1)).toBe(true);
    expect(hideOnMove("show", EDGES_MOVING_MAX + 1)).toBe(false);
    expect(hideOnMove("hide", 3)).toBe(true);
  });
});

describe("inkOf", () => {
  it("sums each edge's length on the stage over its area, and takes the median", () => {
    // Two edges inside a 100 × 100 stage: 30 and 40 long; one fully outside
    const { coverage, medianEdge } = inkOf(Float64Array.from([10, 10, 40, 10, 10, 20, 10, 60, -50, -50, -10, -10]), 100, 100);
    expect(coverage).toBeCloseTo(70 / 10000, 9);
    expect(medianEdge).toBe(40);
  });

  it("cuts an edge at the stage's border", () => {
    expect(inkOf(Float64Array.from([-50, 50, 150, 50]), 100, 100).coverage).toBeCloseTo(100 / 10000, 9);
    expect(inkOf(Float64Array.from([50, 50, 50, 500]), 100, 100).coverage).toBeCloseTo(50 / 10000, 9);
  });
});
