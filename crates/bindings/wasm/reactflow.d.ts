import type { Options } from "./kosmeo.js";
import type { PresetName } from "./entries.js";

/** An entry module to run, as `import("kosmeo/layered")` gives it. */
export interface KosmeoEntry {
  default: (...args: any[]) => Promise<unknown>;
  Options: unknown;
  runLayout: unknown;
}

/** The keys whose setters take more than their getters return: a typed array or a plain number[]. */
type Arrays = {
  captions?: Float32Array | number[] | null;
  edgeType?: Uint32Array | number[] | null;
  edgeWeights?: Float32Array | number[] | null;
  edgeLengths?: Float32Array | number[] | null;
  group?: Uint32Array | number[] | null;
  nodeType?: Uint32Array | number[] | null;
  pinned?: Uint8Array | number[] | null;
  previous?: Float32Array | number[] | null;
  size?: Float32Array | number[] | null;
};

/** `layoutReactFlow`'s options: the engine's Options by name, typed as `Options` reads them, and `engine`. */
export type ReactFlowLayoutOptions = {
  [K in keyof Options as Options[K] extends (...args: never[]) => unknown ? never : K extends "preset" | "engine" | keyof Arrays ? never : K]?: Options[K];
} & Arrays & {
  preset?: PresetName;
  /** An entry module to run (`kosmeo` unless given), or Options' own engine name. */
  engine?: "energy" | "force" | "layered" | KosmeoEntry;
};

/** A React Flow node as `layoutReactFlow` reads it; React Flow's `Node` fits. */
export interface FlowNode {
  id: string;
  measured?: { width?: number; height?: number };
}

/** A React Flow edge as `layoutReactFlow` reads it; React Flow's `Edge` fits. */
export interface FlowEdge {
  source: string;
  target: string;
}

/**
 * `nodes` with `position` set to each one's top-left corner, laid out with `edges`, for React Flow's
 * `setNodes`. Each node is laid out as the rectangle of its `measured.width` and `measured.height`, kept clear of
 * the others; a node not measured yet is a square of twice the default radius (`tuning.defaultRadius`, 7). The
 * layered presets (`layered`, `tree`, `radial`, `balloon`, `circle` and their 3D names) keep a circle of half the
 * diagonal clear instead; with mixed sizes `radial` (and by about 1 px `layered` and `tree` on graphs that aren't
 * trees) can still overlap, unless `clearOverlaps` is true. `options` go to the engine's `Options` (an unknown one
 * throws), but `engine`: an entry module to run (`kosmeo` unless given, such as `await import("kosmeo/layered")`) or
 * Options' own engine name.
 * Setting `size`, `captions` or `tuning.captionGap` hands that to the engine as given. Rejects with the engine's
 * KosmeoError when it refuses, and a RangeError for an edge naming a node not in `nodes`; 2D only.
 */
export function layoutReactFlow<N extends FlowNode>(
  nodes: N[],
  edges: FlowEdge[],
  options?: ReactFlowLayoutOptions,
): Promise<(N & { position: { x: number; y: number } })[]>;
