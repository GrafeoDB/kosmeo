import type { Options } from "./kosmeo.js";
import type { PresetName } from "./entries.js";

/** An entry module to run, as `import("kosmeo/layered")` gives it. */
export interface KosmeoEntry {
  default: (...args: any[]) => Promise<unknown>;
  Options: unknown;
  runLayout: unknown;
}

/**
 * `cy.layout` options for the `kosmeo` layout: Cytoscape's own, `error`, and the engine's Options by name, typed.
 * Annotate a variable with it (`const options: KosmeoLayoutOptions = { name: "kosmeo", ... }`) and pass that:
 * Cytoscape's own types refuse the keys of an object literal its built-in layouts don't have.
 */
export interface KosmeoLayoutOptions extends Omit<EngineOptions, "preset" | "engine" | keyof Arrays>, Arrays {
  name: "kosmeo";
  preset?: PresetName;
  /** An entry module to run (`kosmeo` unless given), or Options' own engine name. */
  engine?: "energy" | "force" | "layered" | KosmeoEntry;
  eles?: unknown;
  fit?: boolean;
  padding?: number;
  animate?: boolean;
  animationDuration?: number;
  animationEasing?: string;
  animateFilter?: (node: any, index: number) => boolean;
  nodeDimensionsIncludeLabels?: boolean;
  spacingFactor?: number;
  transform?: (node: any, position: { x: number; y: number }) => { x: number; y: number };
  zoom?: number;
  pan?: { x: number; y: number };
  ready?: (event: any) => void;
  stop?: (event: any) => void;
  /** Called with the refusal when the engine or the options refuse the run. */
  error?: (error: unknown) => void;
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

/** The engine's options by name, each optional, typed as `Options` reads them. */
type EngineOptions = {
  [K in keyof Options as Options[K] extends (...args: never[]) => unknown ? never : K]?: Options[K];
};

/**
 * Registers the `kosmeo` layout with Cytoscape.js: `cytoscape.use(kosmeo)`, then
 * `cy.layout({ name: "kosmeo", preset: "classic" }).run()`.
 *
 * Cytoscape's own layout options (`fit`, `padding`, `animate`, `animationDuration`, `animationEasing`,
 * `animateFilter`, `nodeDimensionsIncludeLabels`, `spacingFactor`, `transform`, `zoom`, `pan`, `ready`, `stop`)
 * work as in its built-in layouts. Every other option goes to the engine's `Options` (an unknown one throws), but
 * `engine`: an entry module to run (`kosmeo` unless given, such as `await import("kosmeo/layered")`) or Options' own
 * engine name. Each node is laid out as the rectangle of its bounding box (with `nodeDimensionsIncludeLabels`, its
 * label's too), kept clear of the others; the layered presets (`layered`, `tree`, `radial`, `balloon`, `circle` and
 * their 3D names) keep a circle of half its diagonal clear instead, and with mixed sizes `radial` (and by about 1 px
 * `layered` and `tree` on graphs that aren't trees) can still overlap, unless `clearOverlaps` is true. Setting
 * `size`, `captions` or `tuning.captionGap` hands that to the engine as given. The run is asynchronous: `layoutstart`,
 * `layoutready` and `layoutstop` fire when the positions are applied, as with Cytoscape's discrete layouts. A refusal goes to
 * `error(e)` (a KosmeoError for the engine's own), or is thrown as an unhandled rejection without one; 2D only.
 */
export default function register(cytoscape: (type: string, name: string, extension: unknown) => unknown): void;
