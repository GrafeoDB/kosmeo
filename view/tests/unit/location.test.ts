import { Vector3 } from "three";
import { describe, expect, it } from "vitest";
import { graphData } from "../../src/graph/data.js";
import { gridPath, gridStep } from "../../src/location/grid.js";
import { aboveGround, isBehind } from "../../src/graph3d/globe.js";
import { frameOf, locate, mapPositions, middleMeridian, placeInSpace } from "../../src/location/places.js";
import { locationOf, pointOf, pointText, type GraphPoint } from "../../src/location/point.js";
import { fromMap, toGlobe, toMap, wrapLongitude } from "../../src/location/project.js";

const at = (longitude: number, latitude: number): GraphPoint => ({ crs: "wgs-84", longitude, latitude });
const AMSTERDAM = at(4.9041, 52.3676);
const BERLIN = at(13.405, 52.52);
const PARIS = at(2.3522, 48.8566);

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

  it("finds a node's location among its properties", () => {
    expect(locationOf({ properties: { name: "Amsterdam", location: { $point: AMSTERDAM } } })).toEqual(AMSTERDAM);
    expect(locationOf({ properties: { name: "Gus" } })).toBeNull();
  });

  it("writes the latitude first, with a height in metres", () => {
    expect(pointText(AMSTERDAM)).toBe("52.3676, 4.9041");
    expect(pointText({ crs: "wgs-84-3d", longitude: 4.9041, latitude: 52.3676, height: 12 })).toBe("52.3676, 4.9041, 12 m");
    expect(pointText({ crs: "cartesian-3d", x: 3, y: 4, z: 5 })).toBe("x 3, y 4, z 5");
  });
});

describe("the Equal Earth map", () => {
  it("has its published size: 2.05458 times as wide as high", () => {
    const [east, pole] = [toMap(180, 0), toMap(0, 90)];

    expect(east.y).toBe(0);
    expect(pole.x).toBe(0);
    expect(east.x).toBeCloseTo(2.70663, 5);
    expect(east.x / pole.y).toBeCloseTo(2.05458, 4);
  });

  it("keeps areas: a degree square is as large on the map as on the sphere, at any latitude", () => {
    const degree = Math.PI / 180;
    for (const latitude of [0, 30, 52, 75, 88]) {
      const [a, b, c, d] = [toMap(100, latitude), toMap(101, latitude), toMap(101, latitude + 1), toMap(100, latitude + 1)];
      const onMap = Math.abs((c.x - a.x) * (d.y - b.y) - (d.x - b.x) * (c.y - a.y)) / 2;
      const onSphere = degree * (Math.sin((latitude + 1) * degree) - Math.sin(latitude * degree));

      expect(onMap / onSphere, `latitude ${latitude}`).toBeCloseTo(1, 3);
    }
  });

  it("is the same on both sides of the equator and the middle meridian", () => {
    const { x, y } = toMap(40, 50);

    expect(toMap(-40, 50)).toEqual({ x: -x, y });
    expect(toMap(40, -50)).toEqual({ x, y: -y });
  });

  it("reads a place back from the map", () => {
    for (const [longitude, latitude] of [
      [0, 0],
      [4.9041, 52.3676],
      [-179.9, -89],
      [151.2, -33.9],
    ]) {
      const { x, y } = toMap(longitude, latitude);
      const back = fromMap(x, y);

      expect(back.longitude).toBeCloseTo(longitude, 8);
      expect(back.latitude).toBeCloseTo(latitude, 8);
    }
  });

  it("reads a point outside its outline as one on it", () => {
    expect(fromMap(2.71, 0)).toEqual({ longitude: 180, latitude: 0 });
    expect(fromMap(-40, 0)).toEqual({ longitude: -180, latitude: 0 });
    expect(fromMap(0, 1.32).latitude).toBeCloseTo(90, 5);
    expect(fromMap(0, -40).latitude).toBeCloseTo(-90, 5);
  });
});

describe("the globe", () => {
  it("puts Greenwich in front, the east to the right and the north pole on top", () => {
    const round = (point: number[]) => point.map((n) => Math.round(n * 1e9) / 1e9 + 0);

    expect(round(toGlobe(0, 0))).toEqual([0, 0, 1]);
    expect(round(toGlobe(90, 0))).toEqual([1, 0, 0]);
    expect(round(toGlobe(0, 90))).toEqual([0, 1, 0]);
  });

  it("draws a height to scale, and never past the Earth's centre", () => {
    expect(Math.hypot(...toGlobe(30, 40, 6_371_000))).toBeCloseTo(2, 9);
    expect(Math.hypot(...toGlobe(30, 40, -1e9))).toBe(0);
  });
});

describe("the grid", () => {
  // One graph unit is one pixel, the map's middle at the middle of an 800 by 600 stage
  const path = (frame: { meridian?: number; scale: number; middle?: { x: number; y: number } }) =>
    gridPath(
      { ground: "earth", meridian: 0, middle: { x: 0, y: 0 }, ...frame },
      800,
      600,
      ({ x, y }) => ({ x: x - 400, y: 300 - y }),
      ({ x, y }) => ({ x: x + 400, y: 300 - y }),
    );
  const lines = (d: string) => d.split("M").slice(1);

  it("steps in round degrees, finer as the stage shows less", () => {
    expect([180, 90, 40, 12, 1, 0.03].map(gridStep)).toEqual([30, 30, 10, 2, 0.2, 0.005]);
  });

  it("draws the whole Earth as its outline, meridians and parallels every 30 degrees", () => {
    const all = lines(path({ scale: 100 }));

    // 13 meridians, the two edges again, 7 parallels with the poles
    expect(all).toHaveLength(22);
    expect(all).toContain(`${(400 - 270.7).toFixed(1)} 300.0L${(400 + 270.7).toFixed(1)} 300.0`);
  });

  it("draws the outline where the map is cut, not at the 180th meridian", () => {
    const all = lines(path({ scale: 100, meridian: 45 }));

    // 12 meridians at 30 degrees, none of them on the cut at 135 degrees west, and the two edges
    expect(all).toHaveLength(21);
  });

  it("draws a few lines over one city", () => {
    const { x, y } = toMap(0, 52.37);

    const all = lines(path({ scale: 1e6, middle: { x, y }, meridian: 4.9 }));

    expect(all.length).toBeGreaterThan(6);
    expect(all.length).toBeLessThan(30);
  });

  it("is empty beside the map", () => {
    expect(path({ scale: 100, middle: { x: 40, y: 0 } })).toBe("");
  });
});

describe("placing the located nodes", () => {
  const place = (points: Record<string, GraphPoint>, count = Object.keys(points).length) => {
    const all = new Map(Object.entries(points));
    const frame = frameOf(all.values(), "earth", count);
    return { frame, positions: mapPositions(all, frame) };
  };

  it("centres the map on the region its nodes are in, also across the 180th meridian", () => {
    expect(middleMeridian([2, 4, 14])).toBe(8);
    expect(Math.abs(middleMeridian([178, -178]))).toBe(180);
    expect(middleMeridian([170, -160])).toBe(-175);
    expect(middleMeridian([4.9])).toBeCloseTo(4.9, 9);
  });

  it("keeps Greenwich in the middle for nodes around the Earth", () => {
    expect(middleMeridian([-120, 0, 120])).toBe(0);
    expect(middleMeridian([-74, 2, 139])).toBe(0);
  });

  it("brings a longitude back into range", () => {
    expect(wrapLongitude(190)).toBe(-170);
    expect(wrapLongitude(-190)).toBe(170);
    expect(wrapLongitude(45)).toBe(45);
  });

  it("puts the east to the right and the north up, around the graph's origin", () => {
    const { positions } = place({ amsterdam: AMSTERDAM, berlin: BERLIN, paris: PARIS });
    const [amsterdam, berlin, paris] = ["amsterdam", "berlin", "paris"].map((id) => positions.get(id)!);

    expect(berlin.x).toBeGreaterThan(amsterdam.x);
    expect(amsterdam.x).toBeGreaterThan(paris.x);
    expect(amsterdam.y).toBeGreaterThan(paris.y);
    expect(berlin.x + paris.x).toBeCloseTo(0, 6);
  });

  it("gives nodes in one city the same room as nodes around the Earth", () => {
    const extentOf = (positions: Map<string, { x: number; y: number }>) => {
      const all = [...positions.values()];
      const span = (values: number[]) => Math.max(...values) - Math.min(...values);
      return Math.max(span(all.map((p) => p.x)), span(all.map((p) => p.y)));
    };
    const city = place({ a: at(4.9, 52.37), b: at(4.901, 52.371), c: at(4.902, 52.372) });
    const world = place({ a: at(-74, 40.7), b: at(2.4, 48.9), c: at(139.7, 35.7) });

    expect(extentOf(city.positions)).toBeCloseTo(extentOf(world.positions), 6);
  });

  it("opens nodes at one address into places of their own, the first at the address", () => {
    const { positions } = place({ a: AMSTERDAM, b: AMSTERDAM, c: AMSTERDAM });
    const all = [...positions.values()];

    expect(all[0]).toEqual({ x: 0, y: 0 });
    expect(new Set(all.map((p) => `${p.x},${p.y}`)).size).toBe(3);
  });

  it("takes the ground most points are on, and counts the others", () => {
    const { nodes, edges } = {
      nodes: [
        { id: "alix", properties: { at: AMSTERDAM } },
        { id: "gus", properties: { at: PARIS } },
        { id: "desk", properties: { at: { crs: "cartesian", x: 1, y: 2 } } },
        { id: "mia", properties: {} },
      ],
      edges: [],
    };

    const located = locate(graphData(nodes, edges), (node) => node.properties.at as GraphPoint | undefined);

    expect([...located!.points.keys()]).toEqual(["alix", "gus"]);
    expect(located).toMatchObject({ ground: "earth", elsewhere: 1 });
  });

  it("finds nothing where no node has a location, or only one that is not on the Earth", () => {
    const data = graphData([{ id: "alix" }, { id: "gus" }], []);

    expect(locate(data, () => null)).toBeNull();
    expect(locate(data, () => at(0, 200))).toBeNull();
  });
});

describe("placing the located nodes in 3D", () => {
  const inSpace = (points: GraphPoint[]) =>
    placeInSpace(
      graphData(
        points.map((point, i) => ({ id: String(i), properties: { point } })),
        [],
      ),
      (node) => node.properties.point as GraphPoint,
      points.length,
      10,
    )!;

  it("puts every node on the globe's ground", () => {
    const { at: placed, globe } = inSpace([AMSTERDAM, PARIS, at(174.8, -36.8)]);

    for (const [x, y, z] of placed.values()) {
      expect(Math.hypot(x - globe!.centre[0], y - globe!.centre[1], z - globe!.centre[2])).toBeCloseTo(globe!.radius, 6);
    }
  });

  it("keeps the app's own space as it is, without a globe", () => {
    const { at: placed, globe } = inSpace([
      { crs: "cartesian-3d", x: 0, y: 0, z: 0 },
      { crs: "cartesian-3d", x: 4, y: 0, z: 2 },
      { crs: "cartesian", x: 4, y: 2 },
    ]);
    const [a, b, c] = [...placed.values()];

    expect(globe).toBeNull();
    expect((b[2] - a[2]) / (b[0] - a[0])).toBeCloseTo(0.5, 9);
    expect((c[1] - a[1]) / (c[0] - a[0])).toBeCloseTo(0.5, 9);
  });

  it("opens nodes at one address into places of their own", () => {
    const { at: placed } = inSpace([AMSTERDAM, AMSTERDAM, AMSTERDAM, PARIS]);

    expect(new Set([...placed.values()].map(String)).size).toBe(4);
  });

  it("sees what is in front of the globe and not what is behind it", () => {
    const globe = { centre: [0, 0, 0] as [number, number, number], radius: 10, facing: [0, 0, 1] as [number, number, number] };
    const camera = new Vector3(0, 0, 50);

    expect(isBehind(globe, camera, new Vector3(0, 0, 10))).toBe(false);
    expect(isBehind(globe, camera, new Vector3(0, 0, -10))).toBe(true);
    expect(isBehind(globe, camera, new Vector3(0, 30, -10))).toBe(false);
  });

  it("lifts a node off the ground in its own direction, from under the ground too", () => {
    const globe = { centre: [0, 0, 0] as [number, number, number], radius: 10, facing: [0, 0, 1] as [number, number, number] };

    expect(aboveGround([0, 12, 0], globe, 1)).toEqual([0, 12, 0]);
    expect(aboveGround([0, 6, 0], globe, 1)).toEqual([0, 13, 0]);
  });
});
