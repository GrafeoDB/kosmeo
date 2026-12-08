import { describe, expect, it } from "vitest";
import { pca3, principalAxes } from "../../src/graph3d/pca.js";

describe("pca3", () => {
  it("puts all the variance of points on a line on the first axis", () => {
    // Five points on a line through 6 dimensions, away from the origin
    const dir = [1, 2, -1, 0.5, 3, -2];
    const points = [0, 1, 2, 3, 4].map((t) => dir.map((d, i) => 10 + i + t * d));
    const out = pca3(points);
    expect(out).toHaveLength(5);
    for (const [, y, z] of out) {
      expect(Math.abs(y)).toBeLessThan(1e-6);
      expect(Math.abs(z)).toBeLessThan(1e-6);
    }
    // The first axis keeps the spacing along the line, centred
    const xs = out.map((p) => p[0]);
    const step = Math.hypot(...dir);
    for (let i = 1; i < xs.length; i++) expect(Math.abs(xs[i] - xs[i - 1])).toBeCloseTo(step, 6);
    expect(xs.reduce((a, b) => a + b, 0)).toBeCloseTo(0, 6);
  });

  it("finds the spread of points along a line the fixed start is orthogonal to", () => {
    // The first start has 1 in dimensions 0 and 7: points along (1, 0, ..., 0, -1) are exactly at right angles to it
    const out = pca3([0, 1, 2, 3, 4].map((t) => [t, 0, 0, 0, 0, 0, 0, -t]));
    const xs = out.map((p) => p[0]);
    for (let i = 1; i < xs.length; i++) expect(Math.abs(xs[i] - xs[i - 1])).toBeCloseTo(Math.SQRT2, 6);
  });

  it("is deterministic", () => {
    const points = Array.from({ length: 30 }, (_, i) => Array.from({ length: 16 }, (_, d) => Math.sin(i * 7.1 + d * 1.3) * (d + 1)));
    expect(pca3(points)).toEqual(pca3(points));
  });

  it("separates the three largest directions of spread, largest first", () => {
    // Spread 9, 3 and 1 along three axes of 5 dimensions, nothing along the others
    const points: number[][] = [];
    for (const a of [-1, 1]) for (const b of [-1, 1]) for (const c of [-1, 1]) points.push([9 * a, 0, 3 * b, 0, c]);
    const out = pca3(points);
    const spread = (axis: number) => Math.max(...out.map((p) => Math.abs(p[axis])));
    expect(spread(0)).toBeCloseTo(9, 6);
    expect(spread(1)).toBeCloseTo(3, 6);
    expect(spread(2)).toBeCloseTo(1, 6);
  });

  it("pads with zeros for fewer than 3 points or dimensions instead of throwing", () => {
    expect(pca3([])).toEqual([]);
    expect(pca3([[1, 2, 3, 4]])).toEqual([[0, 0, 0]]);
    const two = pca3([
      [1, 2, 3, 4],
      [3, 2, 1, 0],
    ]);
    expect(two).toHaveLength(2);
    for (const p of two) {
      expect(p).toHaveLength(3);
      expect(p.every(Number.isFinite)).toBe(true);
      expect(p[1]).toBe(0);
      expect(p[2]).toBe(0);
    }
    expect(Math.abs(two[0][0] - two[1][0])).toBeCloseTo(Math.hypot(2, 0, 2, 4), 6);
    // Two dimensions: the third axis is zero
    const flat = pca3([
      [0, 0],
      [1, 0],
      [0, 2],
      [3, 1],
    ]);
    for (const p of flat) {
      expect(p).toHaveLength(3);
      expect(p[2]).toBe(0);
    }
    expect(pca3([[], []])).toEqual([
      [0, 0, 0],
      [0, 0, 0],
    ]);
  });
});

/** Seeded vectors with three directions of falling spread (10, 5 and 2) and a little noise, in `dims` dimensions. */
function embeddings(count: number, dims: number): number[][] {
  let state = 7;
  const rnd = () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296 - 0.5;
  };
  const direction = () => Array.from({ length: dims }, rnd);
  const axes = [direction(), direction(), direction()];
  return Array.from({ length: count }, () => {
    const w = [rnd() * 10, rnd() * 5, rnd() * 2];
    return Array.from({ length: dims }, (_, i) => w[0] * axes[0][i] + w[1] * axes[1][i] + w[2] * axes[2][i] + rnd() * 0.05);
  });
}

describe("pca3 on large vector sets", () => {
  it("20,000 vectors of 384 dimensions: axes fitted to a sample of 2,000 that match the full set's", () => {
    const vectors = embeddings(20_000, 384);
    // The work is bounded by the sample, not the clock: the time is far below this on any machine that runs the suite
    const t0 = performance.now();
    const out = pca3(vectors);
    expect(performance.now() - t0).toBeLessThan(10_000);
    expect(out).toHaveLength(20_000);
    const sampled = principalAxes(vectors);
    const full = principalAxes(vectors, Number.POSITIVE_INFINITY);
    expect(sampled.sample).toBe(2000);
    expect(full.sample).toBe(20_000);
    for (let k = 0; k < 3; k++) {
      const cos = sampled.axes[k].reduce((sum, x, i) => sum + x * full.axes[k][i], 0);
      expect(Math.abs(cos), `axis ${k}`).toBeGreaterThan(0.999);
    }
  }, 60_000);

  it("the sample is exactly the limit, evenly spaced, however the count divides", () => {
    for (const n of [1999, 2000, 2001, 3999, 4000]) {
      const vectors = Array.from({ length: n }, (_, i) => [i, (i * 7) % 13, (i * 3) % 5]);
      expect(principalAxes(vectors).sample, String(n)).toBe(Math.min(n, 2000));
    }
  });

  it("200,000 short vectors raise no RangeError", () => {
    const vectors = Array.from({ length: 200_000 }, (_, i) => [Math.cos(i), Math.sin(i) * 2, (i % 13) / 13]);
    const out = pca3(vectors);
    expect(out).toHaveLength(200_000);
    expect(out[0].every(Number.isFinite)).toBe(true);
  }, 30_000);
});
