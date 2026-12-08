import { describe, expect, it } from "vitest";
import { CROSS_SECONDS, FAST, flyStep, look, PITCH_MAX, type FlyKeys } from "../../src/graph3d/fly.js";
import type { Point3 } from "../../src/graph3d/space.js";

const none: FlyKeys = { forward: false, back: false, left: false, right: false, fast: false };
const held = (keys: Partial<FlyKeys>): FlyKeys => ({ ...none, ...keys });
const close = (a: Point3, b: number[]) => a.forEach((c, i) => expect(c).toBeCloseTo(b[i], 9));

describe("fly mode's look", () => {
  // Looking down -z, as three.js's camera starts: x is right, y up
  const ahead: Point3 = [0, 0, -10];

  it("turns right for a move right, looks up for a move up, and keeps the length", () => {
    const right = look(ahead, 100, 0);
    expect(right[0]).toBeGreaterThan(0);
    expect(right[1]).toBeCloseTo(0, 9);
    const up = look(ahead, 0, -100);
    expect(up[1]).toBeGreaterThan(0);
    for (const turned of [right, up]) expect(Math.hypot(...turned)).toBeCloseTo(10, 9);
  });

  it("stops the pitch at 85° up and down", () => {
    for (const [dy, sign] of [
      [-1e6, 1],
      [1e6, -1],
    ] as const) {
      const turned = look(ahead, 0, dy);
      expect(turned[1] / 10).toBeCloseTo(sign * Math.sin(PITCH_MAX), 9);
      // Still turnable sideways from there: never straight up, where yaw would be lost
      expect(Math.hypot(turned[0], turned[2])).toBeGreaterThan(0.5);
    }
  });
});

describe("fly mode's step", () => {
  const extent = 40;
  const speed = extent / CROSS_SECONDS;

  it("goes forward and back along the view, pitch included", () => {
    close(flyStep([0, 0, -10], held({ forward: true }), 1, extent), [0, 0, -speed]);
    close(flyStep([0, 0, -10], held({ back: true }), 1, extent), [0, 0, speed]);
    const s = speed / Math.SQRT2;
    close(flyStep([0, 5, -5], held({ forward: true }), 1, extent), [0, s, -s]);
  });

  it("strafes level, square to the view, whatever the pitch", () => {
    close(flyStep([0, 0, -10], held({ right: true }), 1, extent), [speed, 0, 0]);
    close(flyStep([0, 5, -5], held({ left: true }), 1, extent), [-speed, 0, 0]);
  });

  it("scales with the frame's time and Shift, and a diagonal is no faster", () => {
    close(flyStep([0, 0, -10], held({ forward: true }), 0.016, extent), [0, 0, -speed * 0.016]);
    close(flyStep([0, 0, -10], held({ forward: true, fast: true }), 1, extent), [0, 0, -speed * FAST]);
    expect(Math.hypot(...flyStep([0, 0, -10], held({ forward: true, right: true }), 1, extent))).toBeCloseTo(speed, 9);
  });

  it("stands still with nothing held, or with opposite keys", () => {
    expect(flyStep([0, 0, -10], none, 1, extent)).toEqual([0, 0, 0]);
    expect(flyStep([0, 0, -10], held({ forward: true, back: true }), 1, extent)).toEqual([0, 0, 0]);
  });
});
