// Where a graph's located nodes are drawn, in layout units: on the map or plane (2D), on the globe or in space (3D)
import type { MultiDirectedGraph } from "graphology";
import type { GraphData, GraphNode } from "../graph/data.js";
import { seedPosition } from "../graph/model.js";
import { pointOf, type GraphPoint } from "./point.js";
import { toGlobe, toMap, wrapLongitude } from "./project.js";

/** Reads where a node is; null or undefined for a node without a location. */
export type PositionOf = (node: GraphNode) => GraphPoint | null | undefined;

type Spot = { x: number; y: number };

/** What the located nodes are on: the Earth, for longitudes and latitudes, or the app's own plane or space. */
export type Ground = "earth" | "plane";

/** How a map point becomes a graph position: `(point - middle) * scale`. Kept through an expansion, so nothing moves. */
export interface MapFrame {
  ground: Ground;
  /** The longitude the map is centred on. */
  meridian: number;
  middle: Spot;
  scale: number;
}

const groundOf = (point: GraphPoint): Ground => (point.crs.startsWith("wgs") ? "earth" : "plane");

/** The located nodes' points by id, all on one ground (the one most points are on), and how many are on the other. */
export function locate(result: GraphData, positionOf: PositionOf): { ground: Ground; points: Map<string, GraphPoint>; elsewhere: number } | null {
  const found = { earth: new Map<string, GraphPoint>(), plane: new Map<string, GraphPoint>() };
  for (const node of result.nodes) {
    // Read again as a value, so an app's own point out of range counts as no location too
    const point = pointOf({ $point: positionOf(node) });
    if (point) found[groundOf(point)].set(node.id, point);
  }
  const ground = found.plane.size > found.earth.size ? "plane" : "earth";
  const points = found[ground];
  return points.size === 0 ? null : { ground, points, elsewhere: found.earth.size + found.plane.size - points.size };
}

/**
 * The longitude to centre the map on: the middle of the longitudes when they span less than half the Earth, so a
 * region is drawn without slant and one across the 180th meridian stays whole; else Greenwich, as on a world map.
 */
export function middleMeridian(longitudes: readonly number[]): number {
  const sorted = [...longitudes].sort((a, b) => a - b);
  // The widest gap between neighbours, around the Earth: the longitudes span the rest
  let [gap, start] = [0, 0];
  sorted.forEach((longitude, i) => {
    const before = i === 0 ? sorted[sorted.length - 1] - 360 : sorted[i - 1];
    if (longitude - before > gap) [gap, start] = [longitude - before, longitude];
  });
  return gap > 180 ? wrapLongitude(start + (360 - gap) / 2) : 0;
}

/** The room per node a located graph is scaled to, in layout units: a little over an edge, as the map is not packed. */
const ROOM = 80;
/** What nodes that are all at one place are scaled to span, in Earth radii (about 130 km) or plane units. */
const ONE_PLACE = 0.02;

const onMap = (point: GraphPoint, meridian: number): Spot =>
  "longitude" in point ? toMap(wrapLongitude(point.longitude - meridian), point.latitude) : { x: point.x, y: point.y };

/** The frame that gives the located nodes about the extent a layout of `count` nodes has, so free nodes fit between them. */
export function frameOf(points: Iterable<GraphPoint>, ground: Ground, count: number): MapFrame {
  const all = [...points];
  const meridian = middleMeridian(all.flatMap((point) => ("longitude" in point ? [point.longitude] : [])));
  let [left, right, low, high] = [Infinity, -Infinity, Infinity, -Infinity];
  for (const point of all) {
    const { x, y } = onMap(point, meridian);
    [left, right, low, high] = [Math.min(left, x), Math.max(right, x), Math.min(low, y), Math.max(high, y)];
  }
  const extent = Math.max(right - left, high - low) || ONE_PLACE;
  return { ground, meridian, middle: { x: (left + right) / 2, y: (low + high) / 2 }, scale: (ROOM * Math.sqrt(count)) / extent };
}

/** Each key's place among the same keys before it: 0 for the first node at a place, 1 for the second. */
function crowd(): (key: string) => number {
  const seen = new Map<string, number>();
  return (key) => {
    const nth = seen.get(key) ?? 0;
    seen.set(key, nth + 1);
    return nth;
  };
}

/**
 * Every located node's position in the graph. Nodes at the same place open into a small spiral around it, so each can
 * be read and selected; their cards still say the exact place.
 */
export function mapPositions(points: ReadonlyMap<string, GraphPoint>, frame: MapFrame): Map<string, Spot> {
  const nth = crowd();
  return new Map(
    [...points].map(([id, point]) => {
      const { x, y } = onMap(point, frame.meridian);
      const aside = seedPosition(nth(`${x},${y}`));
      return [id, { x: (x - frame.middle.x) * frame.scale + aside.x, y: (y - frame.middle.y) * frame.scale + aside.y }];
    }),
  );
}

/** A graph's located nodes as placed: where each is, in which frame, and how many points are on the other ground. */
export interface Places {
  at: Map<string, Spot>;
  frame: MapFrame;
  elsewhere: number;
}

/**
 * Puts a graph's located nodes where they are and marks them `located`, so they are never dragged off. `before` is the
 * frame to keep, of the graph this one grew from. Null when no node has a location.
 */
export function placeLocated(graph: MultiDirectedGraph, result: GraphData, positionOf: PositionOf, before: MapFrame | undefined): Places | null {
  const located = locate(result, positionOf);
  if (!located) return null;
  const { ground, points, elsewhere } = located;
  const frame = before?.ground === ground ? before : frameOf(points.values(), ground, graph.order);
  const at = mapPositions(points, frame);
  for (const [id, spot] of at) graph.mergeNodeAttributes(id, { ...spot, located: true });
  return { at, frame, elsewhere };
}

type Spot3 = [number, number, number];

/** The globe the located nodes are on, in layout units. */
export interface Globe {
  centre: Spot3;
  radius: number;
  /** From the centre to the middle of the nodes, on a globe of radius 1: near 0 when they are all around the Earth. */
  facing: Spot3;
}

/** The room per node a located graph is scaled to in 3D, and between nodes at one place, in link lengths. */
const ROOM_3D = 1.5;
const ASIDE_3D = 0.04;

/**
 * Every located node's position in 3D, around the origin: on the globe, which is returned with them, or in the app's
 * own space. `unit` is the layout's link length and `count` the graph's nodes, also those without a location. Nodes at
 * one place open into a spiral as on the map. Null when no node has a location.
 */
export function placeInSpace(
  result: GraphData,
  positionOf: PositionOf,
  count: number,
  unit: number,
): { at: Map<string, Spot3>; globe: Globe | null; elsewhere: number } | null {
  const located = locate(result, positionOf);
  if (!located) return null;
  const spot = (point: GraphPoint, east = 0, north = 0): Spot3 =>
    "longitude" in point
      ? toGlobe(
          point.longitude + east / Math.max(0.01, Math.cos((point.latitude * Math.PI) / 180)),
          point.latitude + north,
          "height" in point ? point.height : 0,
        )
      : [point.x + east, point.y + north, "z" in point ? point.z : 0];
  const spots = [...located.points.values()].map((point) => spot(point));
  // A loop, not Math.min(...): spreading hundreds of thousands of arguments overflows the stack
  const sides = [0, 1, 2].map((axis) => {
    let [low, high, mean] = [Infinity, -Infinity, 0];
    for (const one of spots) [low, high, mean] = [Math.min(low, one[axis]), Math.max(high, one[axis]), mean + one[axis] / spots.length];
    return { low, high, mean };
  });
  const scale = (unit * ROOM_3D * Math.sqrt(count)) / (Math.max(...sides.map(({ low, high }) => high - low)) || ONE_PLACE);
  const middle = sides.map(({ low, high }) => (low + high) / 2);
  const placed = (point: Spot3): Spot3 => [(point[0] - middle[0]) * scale, (point[1] - middle[1]) * scale, (point[2] - middle[2]) * scale];
  const onEarth = located.ground === "earth";
  // In the points' own units: degrees on the Earth
  const aside = ((ASIDE_3D * unit) / scale) * (onEarth ? 180 / Math.PI : 1);
  const nth = crowd();
  const at = new Map(
    [...located.points].map(([id, point], i) => {
      // Rounded, so one place written two ways (longitude 180 and -180, any longitude at a pole) is one place
      const { x, y } = seedPosition(nth(spots[i].map((v) => Math.round(v * 1e9)).join()));
      return [id, placed(spot(point, x * aside, y * aside))];
    }),
  );
  return {
    at,
    globe: onEarth ? { centre: placed([0, 0, 0]), radius: scale, facing: [sides[0].mean, sides[1].mean, sides[2].mean] } : null,
    elsewhere: located.elsewhere,
  };
}
