// Reads a point value as Grafeo writes it: `{ "$point": { "crs": "wgs-84", "longitude": 4.9, "latitude": 52.4 } }`

/** A point on the Earth in degrees (and metres above the ellipsoid), or in a plane or space of the app's own. */
export type GraphPoint =
  | { crs: "wgs-84"; longitude: number; latitude: number }
  | { crs: "wgs-84-3d"; longitude: number; latitude: number; height: number }
  | { crs: "cartesian"; x: number; y: number }
  | { crs: "cartesian-3d"; x: number; y: number; z: number };

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null;

/** A finite number within `limit` of 0; null for anything else. */
const within = (value: unknown, limit = Number.MAX_VALUE): number | null => (typeof value === "number" && Math.abs(value) <= limit ? value : null);

/** A property value's point: a `$point` object, or null for anything else, such as a latitude past 90 degrees. */
export function pointOf(value: unknown): GraphPoint | null {
  const point = isRecord(value) ? value.$point : null;
  if (!isRecord(point)) return null;
  const { crs } = point;
  if (crs === "wgs-84" || crs === "wgs-84-3d") {
    const [longitude, latitude, height] = [within(point.longitude, 180), within(point.latitude, 90), within(point.height)];
    if (longitude === null || latitude === null) return null;
    if (crs === "wgs-84") return { crs, longitude, latitude };
    return height === null ? null : { crs, longitude, latitude, height };
  }
  if (crs !== "cartesian" && crs !== "cartesian-3d") return null;
  const [x, y, z] = [within(point.x), within(point.y), within(point.z)];
  if (x === null || y === null) return null;
  if (crs === "cartesian") return { crs, x, y };
  return z === null ? null : { crs, x, y, z };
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
