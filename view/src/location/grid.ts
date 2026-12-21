// The map's outline with a light grid of meridians and parallels, as an SVG path in stage pixels
import type { MapFrame } from "./places.js";
import { fromMap, toMap } from "./project.js";

type Spot = { x: number; y: number };

/** About how many grid lines cross the stage's wider span, and the widest step between them, in degrees. */
const LINES = 6;
const WIDEST_STEP = 30;
/** Where the stage is looked up to find which part of the Earth it shows, as shares of its width and height. */
const LOOKS = [0, 0.5, 1];
/** The pieces a meridian's curve is drawn in. */
const BENDS = 24;

/** The step between the lines for a span of degrees: 1, 2 or 5 times a power of ten, and 30 for the whole Earth. */
export function gridStep(span: number): number {
  const power = 10 ** Math.floor(Math.log10(span / LINES));
  const step = [1, 2, 5, 10].map((times) => times * power).find((one) => one * LINES >= span) ?? WIDEST_STEP;
  return step > 10 ? WIDEST_STEP : step;
}

/** The grid's path on a `width` by `height` stage; empty where the stage shows no part of the map. */
export function gridPath(
  { meridian, middle, scale }: MapFrame,
  width: number,
  height: number,
  toGraph: (stage: Spot) => Spot,
  toStage: (graph: Spot) => Spot,
): string {
  // What part of the Earth the stage shows
  let [west, east, south, north] = [Infinity, -Infinity, Infinity, -Infinity];
  for (const across of LOOKS) {
    for (const down of LOOKS) {
      const at = toGraph({ x: across * width, y: down * height });
      const { longitude, latitude } = fromMap(at.x / scale + middle.x, at.y / scale + middle.y);
      [west, east] = [Math.min(west, longitude), Math.max(east, longitude)];
      [south, north] = [Math.min(south, latitude), Math.max(north, latitude)];
    }
  }
  if (!(north > south && east > west)) return "";
  // The larger span: a view wide in longitude, or near a pole, would draw thousands of meridians on the latitude's step
  const step = gridStep(Math.max(north - south, east - west));
  // A step further on every side: the meridians bend, so one may cross the stage between two looks
  [west, east] = [Math.max(west - step, -180), Math.min(east + step, 180)];
  [south, north] = [Math.max(south - step, -90), Math.min(north + step, 90)];
  const spot = (longitude: number, latitude: number) => {
    const at = toMap(longitude, latitude);
    const { x, y } = toStage({ x: (at.x - middle.x) * scale, y: (at.y - middle.y) * scale });
    return `${x.toFixed(1)} ${y.toFixed(1)}`;
  };
  const meridianAt = (longitude: number) => `M${Array.from({ length: BENDS + 1 }, (_, i) => spot(longitude, south + ((north - south) * i) / BENDS)).join("L")}`;
  const lines: string[] = [];
  // Longitudes here count from the map's middle; the lines are at the Earth's own round degrees
  for (let k = Math.ceil((west + meridian) / step); k * step <= east + meridian; k++) lines.push(meridianAt(k * step - meridian));
  // The map's two edges
  for (const edge of [-180, 180]) if (west <= edge && edge <= east) lines.push(meridianAt(edge));
  // A parallel is straight on this map
  for (let k = Math.ceil(south / step); k * step <= north; k++) lines.push(`M${spot(west, k * step)}L${spot(east, k * step)}`);
  return lines.join("");
}
