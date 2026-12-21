// Reads a point value as Grafeo writes it: `{ "$point": { "crs": "wgs-84", "longitude": 4.9, "latitude": 52.4 } }`
// Grafeo 0.6.4 marks this tag experimental: pointOf is the kit's one reader of it, so a renamed field changes only here

/** A point on the Earth in degrees (and metres above the ellipsoid), or in a plane or space of the app's own. */
export type GraphPoint =
  | { crs: "wgs-84"; longitude: number; latitude: number }
  | { crs: "wgs-84-3d"; longitude: number; latitude: number; height: number }
  | { crs: "cartesian"; x: number; y: number }
  | { crs: "cartesian-3d"; x: number; y: number; z: number };

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null;

/** A finite number within `limit` of 0; null for anything else. */
const within = (value: unknown, limit = Number.MAX_VALUE): number | null => (typeof value === "number" && Math.abs(value) <= limit ? value : null);

const SYSTEMS: readonly GraphPoint["crs"][] = ["wgs-84", "wgs-84-3d", "cartesian", "cartesian-3d"];
const SRIDS = new Map<number, GraphPoint["crs"]>([
  [4326, "wgs-84"],
  [4979, "wgs-84-3d"],
  [7203, "cartesian"],
  [9157, "cartesian-3d"],
]);
const KEYS = new Set(["x", "y", "z", "longitude", "latitude", "height", "crs", "srid"]);

/**
 * A property value's point, or null for anything else. It reads what Grafeo reads as one: `$point` as the object's
 * only key, holding one system's coordinates, `longitude`, `latitude` (and `height`) or `x`, `y` (and `z`), and
 * optionally a `crs` (a name, in any case) or an `srid` (4326, 4979, 7203 or 9157) naming the system. With a WGS84
 * system, `x`, `y` and `z` are the longitude, latitude and height. Any other key, a null, or a latitude past 90 degrees
 * makes it no point.
 */
export function pointOf(value: unknown): GraphPoint | null {
  if (!isRecord(value) || Object.keys(value).length !== 1 || !("$point" in value)) return null;
  const point = value.$point;
  if (!isRecord(point) || Object.keys(point).some((key) => !KEYS.has(key))) return null;
  const has = (key: string) => point[key] !== undefined;
  const [plane, earth] = [["x", "y", "z"].some(has), ["longitude", "latitude", "height"].some(has)];
  if (plane === earth) return null;
  const named = has("crs") ? SYSTEMS.find((crs) => typeof point.crs === "string" && crs === point.crs.toLowerCase()) : null;
  const numbered = has("srid") ? SRIDS.get(point.srid as number) : null;
  if (named === undefined || numbered === undefined || (named && numbered && named !== numbered)) return null;
  const crs = named ?? numbered ?? (earth ? (has("height") ? "wgs-84-3d" : "wgs-84") : has("z") ? "cartesian-3d" : "cartesian");
  const geographic = crs.startsWith("wgs-84");
  const [a, b, c] = earth ? [point.longitude, point.latitude, point.height] : [point.x, point.y, point.z];
  // Degrees under a Cartesian system's names are read; a longitude under a Cartesian system is not
  if (earth && !geographic) return null;
  const [first, second, third] = [within(a, geographic ? 180 : undefined), within(b, geographic ? 90 : undefined), within(c)];
  if (first === null || second === null || crs.endsWith("-3d") !== (c !== undefined) || (c !== undefined && third === null)) return null;
  switch (crs) {
    case "wgs-84":
      return { crs, longitude: first, latitude: second };
    case "wgs-84-3d":
      return { crs, longitude: first, latitude: second, height: third! };
    case "cartesian":
      return { crs, x: first, y: second };
    case "cartesian-3d":
      return { crs, x: first, y: second, z: third! };
  }
}

/** A point as a card writes it: `52.3676, 4.9041` (latitude first), a height in metres, and a Cartesian point's axes. */
export function pointText(point: GraphPoint): string {
  switch (point.crs) {
    case "wgs-84":
      return `${point.latitude}, ${point.longitude}`;
    case "wgs-84-3d":
      return `${point.latitude}, ${point.longitude}, ${point.height} m`;
    case "cartesian":
      return `x ${point.x}, y ${point.y}`;
    case "cartesian-3d":
      return `x ${point.x}, y ${point.y}, z ${point.z}`;
  }
}

/** The first of a node's properties that is a point: pass it as a view's `positionOf` where nodes have one location. */
export function locationOf(node: { properties: Readonly<Record<string, unknown>> }): GraphPoint | null {
  for (const value of Object.values(node.properties)) {
    const point = pointOf(value);
    if (point) return point;
  }
  return null;
}
