/** `String(value)`, or the `[object Type]` tag when the value has no working `toString` (a null-prototype object). */
function fallback(value: unknown): string {
  try {
    return String(value);
  } catch {
    try {
      return Object.prototype.toString.call(value);
    } catch {
      return "[object]";
    }
  }
}

/** The shortest decimal that reads back as the same float32, so 0.1 stays 0.1 and not 0.10000000149011612. */
// shortcut: about 1 µs a value, so a 1000×1536 vector tab takes about 1.7 s on the main thread; format per visible row or in a worker once such tabs are common
function shortest32(x: number): number {
  if (!Number.isFinite(x)) return x;
  // 9 significant digits always read back; more digits never stop reading back, so a binary search finds the fewest
  let lo = 1;
  let hi = 9;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (Math.fround(Number(x.toPrecision(mid))) === x) hi = mid;
    else lo = mid + 1;
  }
  return Number(x.toPrecision(lo));
}

/** toJson's replacer: a bigint as its digits (a string), a typed array as an array of its numbers. */
export function replace(_key: string, v: unknown): unknown {
  if (typeof v === "bigint") return v.toString();
  // An engine vector: a JSON array of its numbers, not an object keyed by index
  if (v instanceof Float32Array) return Array.from(v, shortest32);
  if (ArrayBuffer.isView(v) && !(v instanceof DataView)) return Array.from(v as unknown as ArrayLike<unknown>);
  return v;
}

/**
 * `JSON.stringify` that writes a bigint as its decimal digits instead of throwing, and a typed array (an engine
 * vector) as an array of its numbers. It never throws: a value JSON cannot write (a circular one) comes back as
 * `String(value)`, or as its `[object Type]` tag.
 */
export function toJson(value: unknown, indent?: number): string {
  try {
    return JSON.stringify(value, replace, indent) ?? fallback(value);
  } catch {
    return fallback(value);
  }
}
