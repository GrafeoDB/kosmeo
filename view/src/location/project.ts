// The two projections: the Equal Earth map and the globe. Pure math, so the tests run it in Node.

const RADIANS = Math.PI / 180;
/** The Earth's mean radius, in metres. */
const EARTH_RADIUS = 6_371_000;

// Equal Earth (Šavrič, Patterson and Jenny, 2018): its polynomial's coefficients
const [A1, A2, A3, A4] = [1.340264, -0.081106, 0.000893, 0.003796];
const WIDTH = Math.sqrt(3) / 2;
/** The parametric latitude of the poles. */
const POLE = Math.PI / 3;

/** A longitude brought into -180 to 180, such as one counted from another meridian. */
export function wrapLongitude(longitude: number): number {
  return longitude - 360 * Math.round(longitude / 360);
}

/** The polynomial of the map's y at the parametric latitude `t`, and its slope there, which x is divided by. */
function northing(t: number): { y: number; slope: number } {
  const t2 = t * t;
  const t6 = t2 * t2 * t2;
  return { y: t * (A1 + A2 * t2 + t6 * (A3 + A4 * t2)), slope: A1 + 3 * A2 * t2 + t6 * (7 * A3 + 9 * A4 * t2) };
}

/**
 * A place on the Equal Earth map, in Earth radii from its centre, y growing to the north. Areas keep their size, so
 * nodes are as dense on the map as on the Earth. `longitude` counts from the map's middle meridian, -180 to 180.
 */
export function toMap(longitude: number, latitude: number): { x: number; y: number } {
  const t = Math.asin(WIDTH * Math.sin(latitude * RADIANS));
  const { y, slope } = northing(t);
  return { x: (longitude * RADIANS * Math.cos(t)) / (WIDTH * slope), y };
}

const clamp = (value: number, limit: number) => Math.min(limit, Math.max(-limit, value));

/** The place at a point of the map, `toMap` the other way round; for a point outside the map, one on its edge. */
export function fromMap(x: number, y: number): { longitude: number; latitude: number } {
  const inside = clamp(y, northing(POLE).y);
  // Newton's method: the polynomial is nearly straight, so a few steps reach the last digit
  let t = inside / A1;
  for (let step = 0; step < 8; step++) {
    const at = northing(t);
    t -= (at.y - inside) / at.slope;
  }
  const longitude = (x * WIDTH * northing(t).slope) / Math.cos(t) / RADIANS;
  return { longitude: clamp(longitude, 180), latitude: Math.asin(clamp(Math.sin(t) / WIDTH, 1)) / RADIANS };
}

/**
 * A place on a globe of radius 1: y to the north pole, z to where the Greenwich meridian crosses the equator. A height
 * is drawn to scale, so a satellite stands off the globe and a mountain does not.
 */
export function toGlobe(longitude: number, latitude: number, height = 0): [number, number, number] {
  const radius = Math.max(0, 1 + height / EARTH_RADIUS);
  const [lambda, phi] = [longitude * RADIANS, latitude * RADIANS];
  return [radius * Math.cos(phi) * Math.sin(lambda), radius * Math.sin(phi), radius * Math.cos(phi) * Math.cos(lambda)];
}
