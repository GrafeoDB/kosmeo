// What runs against what: the cells of roadmap 0.4.0 item 12 that the harness covers. A rival's name is its entry in
// js/layouts.ts, python/cell.py or NATIVE (run.ts); `*` marks one that takes a number of iterations, so it also runs
// with kosmeo's own time to fill (matched time).

export const ENVIRONMENTS = ["browser", "node", "native", "python"] as const;
export type Environment = (typeof ENVIRONMENTS)[number];

export interface Family {
  name: string;
  dims: 2 | 3;
  /** kosmeo's presets, without the word kosmeo; `plain tree` is `tree` without what wraps and stacks it. */
  presets: string[];
  /** The generated graphs, run at every size, and the real ones (examples/), run as they are. */
  generated: string[];
  real: string[];
  /** Generated graphs of another shape, run at fewer sizes so a run stays affordable. */
  shapes?: string[];
  /** The generated graphs that also run above 20,000 nodes: those whose crossings can still be counted there. */
  large?: string[];
  /** Where overlaps are counted: in the drawing fitted to one square, or as returned by libraries that took the size. */
  overlaps: "overlaps" | "overlaps_native";
  rivals: Record<"javascript" | "native" | "python", string[]>;
}

const SPARSE = ["gnm", "clustered", "mesh"];
const REAL = ["netscience", "polblogs", "counties"];
const SHAPES = ["dense", "bipartite", "disconnected"];
/** An example of each shape, in the same order. */
const REAL_SHAPES = ["ams", "flavor-bi", "flavor"];

export const FAMILIES: Family[] = [
  {
    name: "force",
    dims: 2,
    presets: ["classic", "multilevel"],
    generated: SPARSE,
    real: [...REAL, ...REAL_SHAPES],
    shapes: SHAPES,
    large: ["mesh"],
    overlaps: "overlaps",
    rivals: {
      javascript: ["d3-force*", "graphology ForceAtlas2*", "ngraph*", "egraph ForceAtlas2*", "Graphviz sfdp (WASM)"],
      native: ["Graphviz sfdp", "egraph ForceAtlas2"],
      python: ["NetworkX spring*", "NetworkX ForceAtlas2*", "igraph Fruchterman-Reingold*", "igraph DrL", "egraph ForceAtlas2*"],
    },
  },
  {
    name: "stress",
    dims: 2,
    presets: ["stress"],
    generated: SPARSE,
    real: [...REAL, ...REAL_SHAPES],
    shapes: SHAPES,
    overlaps: "overlaps",
    rivals: {
      javascript: ["egraph full SGD*", "egraph sparse SGD*", "Graphviz neato (WASM)", "Graphviz neato SGD (WASM)", "WebCola", "ELK stress"],
      native: ["Graphviz neato", "Graphviz neato SGD", "egraph full SGD", "egraph sparse SGD"],
      python: ["s_gd2", "s_gd2 sparse", "egraph full SGD*", "egraph sparse SGD*", "igraph Kamada-Kawai", "NetworkX Kamada-Kawai"],
    },
  },
  {
    name: "kosmeo",
    dims: 2,
    presets: ["kosmeo"],
    generated: SPARSE,
    real: [...REAL, ...REAL_SHAPES],
    shapes: SHAPES,
    overlaps: "overlaps_native",
    rivals: {
      javascript: ["cytoscape.js fcose", "ELK stress", "Graphviz neato without overlaps (WASM)"],
      native: ["Graphviz neato without overlaps"],
      python: [],
    },
  },
  {
    name: "springs",
    dims: 2,
    presets: ["springs"],
    generated: SPARSE,
    real: REAL,
    overlaps: "overlaps",
    rivals: {
      javascript: ["d3-force*", "cytoscape.js cose*", "Graphviz fdp (WASM)"],
      native: ["Graphviz fdp"],
      python: ["NetworkX spring*", "igraph Fruchterman-Reingold*"],
    },
  },
  {
    name: "layered",
    dims: 2,
    presets: ["layered"],
    generated: ["dag"],
    real: ["go-cellcycle", "cldr", "reactome"],
    overlaps: "overlaps_native",
    rivals: {
      javascript: ["dagre", "ELK layered", "Graphviz dot (WASM)"],
      native: ["Graphviz dot"],
      python: ["igraph Sugiyama", "grandalf"],
    },
  },
  {
    name: "tree",
    dims: 2,
    presets: ["tree", "plain tree"],
    generated: ["tree"],
    real: ["flare", "uralic", "cpython-lib"],
    large: ["tree"],
    overlaps: "overlaps_native",
    rivals: {
      javascript: ["d3-hierarchy tree", "ELK mrtree", "dagre", "Graphviz dot (WASM)"],
      native: ["Graphviz dot"],
      python: ["igraph Reingold-Tilford"],
    },
  },
  {
    name: "radial",
    dims: 2,
    presets: ["radial"],
    generated: ["tree"],
    real: ["flare", "uralic", "cpython-lib"],
    large: ["tree"],
    // Fitted: the caller sets how far apart the rings of d3-hierarchy and igraph are
    overlaps: "overlaps",
    rivals: {
      javascript: ["d3-hierarchy radial tree", "Graphviz twopi (WASM)"],
      native: ["Graphviz twopi", "OGDF radial tree"],
      python: ["igraph Reingold-Tilford circular"],
    },
  },
  {
    name: "balloon",
    dims: 2,
    presets: ["balloon"],
    generated: ["tree"],
    real: ["flare", "uralic", "cpython-lib"],
    large: ["tree"],
    overlaps: "overlaps_native",
    rivals: { javascript: [], native: ["OGDF balloon"], python: [] },
  },
  {
    name: "focus",
    dims: 2,
    presets: ["focus"],
    generated: SPARSE,
    real: REAL,
    overlaps: "overlaps_native",
    rivals: {
      javascript: ["cytoscape.js concentric", "Graphviz twopi (WASM)"],
      native: ["Graphviz twopi"],
      python: [],
    },
  },
  {
    name: "grouped",
    dims: 2,
    presets: ["grouped"],
    generated: ["communities"],
    real: REAL,
    overlaps: "overlaps_native",
    rivals: {
      javascript: ["cytoscape.js fcose with groups", "Graphviz fdp with clusters (WASM)"],
      native: ["Graphviz fdp with clusters"],
      python: [],
    },
  },
  {
    name: "circle",
    dims: 2,
    presets: ["circle"],
    // The tree first, so a trial has it: circo finishes there at every size, and on few of the denser graphs
    generated: ["tree", ...SPARSE],
    real: ["flare", ...REAL],
    overlaps: "overlaps_native",
    rivals: {
      javascript: ["cytoscape.js circle", "Graphviz circo (WASM)"],
      native: ["Graphviz circo", "OGDF circular"],
      python: ["NetworkX circular", "igraph circle"],
    },
  },
  {
    name: "force-3d",
    dims: 3,
    presets: ["classic", "multilevel"],
    generated: SPARSE,
    real: REAL,
    overlaps: "overlaps",
    rivals: {
      javascript: ["d3-force-3d*", "ngraph*", "egraph ForceAtlas2*"],
      native: ["Graphviz sfdp", "egraph ForceAtlas2"],
      python: ["NetworkX spring*", "igraph Fruchterman-Reingold*", "igraph DrL", "egraph ForceAtlas2*"],
    },
  },
  {
    name: "stress-3d",
    dims: 3,
    presets: ["stress"],
    generated: SPARSE,
    real: REAL,
    overlaps: "overlaps",
    rivals: {
      javascript: ["egraph full SGD*", "egraph sparse SGD*", "Graphviz neato SGD (WASM)"],
      native: ["Graphviz neato", "Graphviz neato SGD", "egraph full SGD", "egraph sparse SGD"],
      python: ["egraph full SGD*", "egraph sparse SGD*", "igraph Kamada-Kawai", "NetworkX Kamada-Kawai"],
    },
  },
];

export interface Mode {
  sizes: number[];
  /** The sizes of a family's `shapes`. */
  shapeSizes: number[];
  /** The sizes added for a family's `large`. */
  largeSizes: number[];
  real: boolean;
  /** The generated graphs of a family that run, from the first; its `large` ones always do. */
  kinds: number;
  /** Warm runs, each with its own seed. */
  repeats: number;
  /** A cell stops repeating once its runs took this long. */
  enoughMs: number;
  /** A cell is given up after this. */
  timeoutMs: number;
}
export const REAL_RUN: Mode = {
  sizes: [100, 1_000, 5_000, 20_000],
  shapeSizes: [1_000, 5_000],
  largeSizes: [50_000],
  real: true,
  kinds: Infinity,
  repeats: 7,
  enoughMs: 60_000,
  timeoutMs: 300_000,
};
export const TRIAL: Mode = {
  sizes: [100, 1_000, 5_000],
  shapeSizes: [1_000],
  largeSizes: [50_000],
  real: false,
  kinds: 2,
  repeats: 2,
  enoughMs: 5_000,
  timeoutMs: 30_000,
};

/** The names of the graphs a family runs on: each kind from small to large, then the other shapes, then the real ones. */
export function graphsOf(family: Family, mode: Mode): string[] {
  const at = (kinds: string[], sizes: number[]) => kinds.flatMap((kind) => sizes.map((n) => `${kind}-${n}`));
  const isLarge = (kind: string) => family.large?.includes(kind) ?? false;
  const kinds = family.generated.filter((kind, i) => i < mode.kinds || isLarge(kind));
  return [
    // The large size comes after the others, so a library that ran out of time or memory before isn't tried there
    ...kinds.flatMap((kind) => at([kind], isLarge(kind) ? [...mode.sizes, ...mode.largeSizes] : mode.sizes)),
    ...at(family.shapes ?? [], mode.shapeSizes),
    ...(mode.real ? family.real : []),
  ];
}
