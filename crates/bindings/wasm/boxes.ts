// The core of `kosmeo/cytoscape` and `kosmeo/reactflow`: lays out nodes drawn as width x height rectangles and
// returns their centres. Not an entry of its own; the package ships it as boxes.js, this file with its types stripped.
import { entryOf } from "./entries.js";

// What an entry module gives: `kosmeo`, `kosmeo/asset`, `kosmeo/layered`, ...
interface Engine {
  default: () => Promise<unknown>;
  Options: new () => Record<string, unknown> & { free(): void };
  runLayout(nodeCount: number, edges: Uint32Array, options: unknown, run?: unknown): Promise<{ positions: Float32Array; free?(): void }>;
}

/** A node's drawn size. */
export type Box = { width: number; height: number };

function refused(message: string, code: string, detail: Record<string, unknown>): Error {
  return Object.assign(new Error(message), { name: "KosmeoError", code, detail });
}

/**
 * The centres (flat x, y per node) of `boxes` laid out with `edges` (index pairs). `options` go to the engine's
 * Options, but `engine`: a string is Options' own `engine`, a module is the entry to run, `kosmeo` unless given.
 * Each box is the node's circle plus a caption box reaching to its right edge (captionGap 0), so the engine keeps
 * the whole rectangle clear; the layered presets, which place without caption boxes, get a circle of half the
 * diagonal instead. A caller's own `size`, `captions` or `tuning.captionGap` turn that off: theirs go to the engine
 * as given, with half the diagonal for a node they give no size.
 */
export async function layoutBoxes(boxes: Box[], edges: number[], options: Record<string, unknown> = {}): Promise<Float32Array> {
  const { engine, ...rest } = options;
  const module = (engine !== null && typeof engine === "object" ? engine : await import("kosmeo")) as Engine;
  if (engine !== undefined && typeof engine !== "object") rest.engine = engine;
  const tuning = (rest.tuning ?? {}) as Record<string, unknown>;
  const family = typeof rest.preset === "string" ? entryOf(rest.preset) : rest.engine ?? "energy";
  const theirs = rest.size !== undefined || rest.captions !== undefined || tuning.captionGap !== undefined;
  const rectangles = family !== "layered" && !theirs;
  const r = boxes.map(({ width, height }) => (rectangles ? Math.min(width, height) / 2 : Math.hypot(width, height) / 2));
  if (rectangles) {
    rest.captions = Float32Array.from(boxes.flatMap(({ width, height }, i) => [width - r[i], height]));
    rest.tuning = { ...tuning, captionGap: 0 };
  }
  if (rest.size === undefined) rest.size = Float32Array.from(r);

  await module.default();
  const opts = new module.Options();
  try {
    for (const [key, value] of Object.entries(rest)) opts[key] = value;
    const result = await module.runLayout(boxes.length, Uint32Array.from(edges), opts, { frames: false });
    const centres = Float32Array.from(result.positions);
    result.free?.();
    if (centres.length !== 2 * boxes.length) {
      throw refused("this adapter lays out in 2D; leave `dimensions` and the 3D preset names out", "Unsupported", { dimensions: 3 });
    }
    // The engine's point is the circle's centre; the rectangle reaches width - r to its right
    if (rectangles) boxes.forEach(({ width }, i) => (centres[2 * i] += width / 2 - r[i]));
    return centres;
  } finally {
    opts.free();
  }
}
