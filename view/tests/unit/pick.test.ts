import { describe, expect, it } from "vitest";
import { isTap, PICK_RADIUS, pickNearest } from "../../src/graph3d/pick.js";

describe("isTap", () => {
  it("counts a press and release at the same spot as a tap", () => {
    expect(isTap({ x: 100, y: 100 }, { x: 103, y: 98 })).toBe(true);
  });

  it("counts a press that moved away as a drag", () => {
    expect(isTap({ x: 100, y: 100 }, { x: 140, y: 100 })).toBe(false);
  });
});

describe("pickNearest", () => {
  const points = [
    { id: "bert", x: 100, y: 100 },
    { id: "gpt", x: 130, y: 100 },
  ];

  it("picks the point nearest the pointer", () => {
    expect(pickNearest(points, 120, 101, 28)).toBe("gpt");
    expect(pickNearest(points, 108, 99, 28)).toBe("bert");
  });

  it("picks nothing when no point is within the radius", () => {
    expect(pickNearest(points, 100, 160, 28)).toBeNull();
  });

  it("reaches further for a finger than for a mouse", () => {
    expect(pickNearest(points, 100, 120, PICK_RADIUS.mouse)).toBeNull();
    expect(pickNearest(points, 100, 120, PICK_RADIUS.touch)).toBe("bert");
  });
});
