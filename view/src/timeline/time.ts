// The timeline's reading of dates: strict ISO 8601 strings and Date objects, the auto pick, and the bins

const DAY = 86_400_000;
// A date, or a date and time with an optional zone; years of four digits (a minus before them for years before 1)
// or six with a sign, as ISO 8601's expanded years
const ISO = /^([+-]\d{6}|-?\d{4})-(\d{2})-(\d{2})(?:T(\d{2}):(\d{2})(?::(\d{2})(?:\.(\d{1,9}))?)?(Z|[+-]\d{2}:\d{2})?)?$/;

/** Epoch milliseconds of a UTC date and time, years 0 to 99 and before year 0 included (Date.UTC reads 0 to 99 as 1900s). */
function utc(year: number, month: number, day: number, hours = 0, minutes = 0, seconds = 0, ms = 0): number {
  const date = new Date(0);
  date.setUTCFullYear(year, month, day);
  date.setUTCHours(hours, minutes, seconds, ms);
  return date.getTime();
}

/** A strict ISO 8601 date or datetime string's time in epoch milliseconds, or null for anything else. */
export function isoTime(text: string): number | null {
  const parts = ISO.exec(text);
  if (!parts) return null;
  const [year, month, day] = [Number(parts[1]), Number(parts[2]) - 1, Number(parts[3])];
  const [hours, minutes, seconds] = [Number(parts[4] ?? 0), Number(parts[5] ?? 0), Number(parts[6] ?? 0)];
  if (month > 11 || day < 1 || hours > 23 || minutes > 59 || seconds > 59) return null;
  const time = utc(year, month, day, hours, minutes, seconds, Number((parts[7] ?? "0").padEnd(3, "0").slice(0, 3)));
  // The 30th of February rolls over into March
  if (new Date(time).getUTCDate() !== day) return null;
  const zone = parts[8];
  if (!zone || zone === "Z") return time;
  const offset = (Number(zone.slice(1, 3)) * 60 + Number(zone.slice(4, 6))) * 60_000;
  return zone[0] === "-" ? time + offset : time - offset;
}

/** A value's time: a Date, a strict ISO 8601 string, and with `numbers` a finite number as epoch milliseconds; else null. */
export function timeOfValue(value: unknown, numbers: boolean): number | null {
  if (value instanceof Date) return Number.isNaN(value.getTime()) ? null : value.getTime();
  if (typeof value === "string") return isoTime(value);
  return numbers && typeof value === "number" && Number.isFinite(value) ? value : null;
}

/**
 * The property "auto" picks over nodes and edges: one with at least 90% of its non-null values Dates or strict ISO
 * 8601 strings (numbers never count), the most dated values winning, then the first by name. Null when none qualifies.
 */
export function autoProperty(items: readonly { properties: Readonly<Record<string, unknown>> }[]): string | null {
  const counts = new Map<string, { values: number; dated: number }>();
  for (const item of items) {
    for (const [key, value] of Object.entries(item.properties)) {
      if (value === null || value === undefined) continue;
      const count = counts.get(key) ?? { values: 0, dated: 0 };
      count.values += 1;
      if (timeOfValue(value, false) !== null) count.dated += 1;
      counts.set(key, count);
    }
  }
  let best: string | null = null;
  let most = 0;
  for (const key of [...counts.keys()].sort()) {
    const { values, dated } = counts.get(key)!;
    if (dated > most && dated >= 0.9 * values) [best, most] = [key, dated];
  }
  return best;
}

export type BinUnit = "day" | "month" | "year";

export interface Bins {
  unit: BinUnit;
  /** Where each bin starts, and after the last one where it ends: bin k holds times from edges[k] up to edges[k + 1]. */
  edges: number[];
}

/**
 * Bins over the times from `min` to `max`: days for a span up to 92 days, months up to 3 years, years beyond, each
 * starting on its calendar boundary. shortcut: years only past 3 years, so a span of millennia draws thousands of thin
 * bars; add decades and centuries when a graph needs them.
 */
export function binsOf(min: number, max: number): Bins {
  const span = max - min;
  const unit: BinUnit = span <= 92 * DAY ? "day" : span <= 1096 * DAY ? "month" : "year";
  const start = new Date(min);
  const [year, month, day] = [start.getUTCFullYear(), start.getUTCMonth(), start.getUTCDate()];
  const edgeAt = (k: number) => (unit === "year" ? utc(year + k, 0, 1) : unit === "month" ? utc(year, month + k, 1) : utc(year, month, day + k));
  const edges = [edgeAt(0)];
  while (edges[edges.length - 1] <= max) edges.push(edgeAt(edges.length));
  return { unit, edges };
}

/** The bin a time falls in (clamped to the first and last), by binary search. */
export function binOf(bins: Bins, time: number): number {
  let [low, high] = [0, bins.edges.length - 2];
  while (low < high) {
    const middle = (low + high + 1) >> 1;
    if (bins.edges[middle] <= time) low = middle;
    else high = middle - 1;
  }
  return low;
}

const pad = (n: number, width: number) => String(Math.abs(n)).padStart(width, "0");

/** A bin's name as ISO 8601 writes it, as precise as its unit: "1998", "1998-03", "1998-03-15"; "-0044" before year 1. */
export function binName(bins: Bins, k: number): string {
  const date = new Date(bins.edges[k]);
  const year = date.getUTCFullYear();
  const name = `${year < 0 ? "-" : ""}${pad(year, 4)}`;
  if (bins.unit === "year") return name;
  const month = `${name}-${pad(date.getUTCMonth() + 1, 2)}`;
  return bins.unit === "month" ? month : `${month}-${pad(date.getUTCDate(), 2)}`;
}
