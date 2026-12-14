import { describe, expect, it } from "vitest";
import { pointOf, pointText, type GraphPoint } from "../../src/location/point.js";

const at = (longitude: number, latitude: number): GraphPoint => ({ crs: "wgs-84", longitude, latitude });
const AMSTERDAM = at(4.9041, 52.3676);

describe("reading a point", () => {
  it("reads each of Grafeo's four coordinate systems", () => {
    const points: GraphPoint[] = [
      AMSTERDAM,
      { crs: "wgs-84-3d", longitude: 4.9041, latitude: 52.3676, height: 12 },
      { crs: "cartesian", x: 3, y: 4 },
      { crs: "cartesian-3d", x: 3, y: 4, z: 5 },
    ];

    for (const point of points) expect(pointOf({ $point: point }), point.crs).toEqual(point);
  });

  it("refuses degrees that are not on the Earth", () => {
    for (const [longitude, latitude] of [
      [0, 90.1],
      [0, -91],
      [180.5, 0],
      [-181, 0],
    ]) {
      expect(pointOf({ $point: { crs: "wgs-84", longitude, latitude } }), `${longitude}, ${latitude}`).toBeNull();
    }
  });

  it("refuses a missing, infinite or text coordinate, and an unknown system", () => {
    for (const point of [
      { crs: "wgs-84", longitude: 4.9 },
      { crs: "wgs-84-3d", longitude: 4.9, latitude: 52.4 },
      { crs: "wgs-84", longitude: "4.9", latitude: 52.4 },
      { crs: "cartesian", x: Number.NaN, y: 1 },
      { crs: "cartesian", x: Number.POSITIVE_INFINITY, y: 1 },
      { crs: "cartesian-3d", x: 1, y: 1 },
      { crs: "mars-2000", x: 1, y: 1 },
      { x: 1, y: 1 },
    ]) {
      expect(pointOf({ $point: point }), JSON.stringify(point)).toBeNull();
    }
  });

  it("refuses a value that is not a point at all", () => {
    for (const value of [null, undefined, 4.9, "52.4, 4.9", [4.9, 52.4], {}, { $point: null }, { $date: "2026-01-01" }]) {
      expect(pointOf(value), JSON.stringify(value)).toBeNull();
    }
  });

  it("writes the latitude first, with a height in metres", () => {
    expect(pointText(AMSTERDAM)).toBe("52.3676, 4.9041");
    expect(pointText({ crs: "wgs-84-3d", longitude: 4.9041, latitude: 52.3676, height: 12 })).toBe("52.3676, 4.9041, 12 m");
    expect(pointText({ crs: "cartesian-3d", x: 3, y: 4, z: 5 })).toBe("x 3, y 4, z 5");
  });
});
