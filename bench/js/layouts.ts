// Every JavaScript and WebAssembly layout, behind one shape, for Node and the page alike. `load` imports a library and
// gives the maker of a run; a run's input (the library's own graph object) is built before its clock starts and its
// positions are read after it stops, so only the layout is timed. kosmeo takes flat arrays: its copy of them is timed.
// `settings` says what differs from a library's defaults, and goes into the results as it is.

export interface Graph {
  nodes: number;
  edges: Uint32Array;
  /** The group of each node, for the layouts that keep groups together. */
  groups?: number[];
}
export interface Run {
  run(): unknown;
  positions(): Float32Array;
}
/** One run: `iterations` unset is the library's own stop. */
export type Maker = (graph: Graph, seed: number, iterations?: number) => Run;
export interface Library {
  load(dims: 2 | 3): Promise<Maker>;
  settings: string;
}

/** The node every library is told to draw: radius 7, kosmeo's default. */
const SIZE = 14;
/** The edge length given where a library asks for one: kosmeo's default. */
const EDGE = 55;

const links = (g: Graph) =>
  Array.from({ length: g.edges.length / 2 }, (_, i) => ({ source: g.edges[2 * i], target: g.edges[2 * i + 1] }));
const ids = (g: Graph) => Array.from({ length: g.nodes }, (_, i) => i);

/** Positions from `at(node)`, flat. */
function flat(g: Graph, dims: number, at: (v: number) => ArrayLike<number>): Float32Array {
  const out = new Float32Array(g.nodes * dims);
  for (let v = 0; v < g.nodes; v++) out.set(Array.prototype.slice.call(at(v), 0, dims), v * dims);
  return out;
}

/** A seeded generator for the libraries that take one or need random starting positions (mulberry32). */
function random(seed: number): () => number {
  let state = seed;
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), state | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 2 ** 32;
  };
}

/** What makes kosmeo draw a tree as the other tidy trees do: one row per level, without rows of subtrees or stacked leaves. */
const PLAIN_TREE = { treeStyle: "tidy", subtreeRows: false, leafStacking: false };

const kosmeo = (preset: string, set: Record<string, unknown> = {}): Library => ({
  settings: `preset ${preset}, ${Object.keys(set).length ? JSON.stringify(set) : "defaults"}; measures off, as no other library takes them; CPU`,
  async load(dims) {
    const engine: any = await import("../../crates/bindings/wasm/pkg/index.js");
    await engine.default();
    const { Layout, Options } = engine;
    return (g, seed) => {
      const options = new Options();
      options.preset = preset;
      options.dimensions = dims;
      options.seed = seed;
      options.measures = false;
      Object.assign(options, set);
      // The other presets take no groups
      if (preset === "grouped" && g.groups) options.group = Uint32Array.from(g.groups);
      let positions: Float32Array;
      return {
        run() {
          const layout = new Layout(g.nodes, g.edges, options);
          while (!layout.step(g.nodes));
          const result = layout.result();
          positions = result.positions;
          result.free();
          layout.free();
        },
        positions: () => positions,
      };
    };
  },
});

/** d3-force's documented simulation, and d3-force-3d's, which has the same interface. */
function d3(load: () => Promise<any>, dims: number): Promise<Maker> {
  return load().then((force) => (g, seed, iterations) => {
    const nodes: any[] = ids(g).map(() => ({}));
    const link = links(g);
    // The documented way to run a fixed number of ticks: the cooling reaches alphaMin at the last one (300 by default)
    const ticks = iterations ?? 300;
    return {
      run() {
        force
          .forceSimulation(nodes, dims)
          .randomSource(random(seed))
          .alphaDecay(1 - 0.001 ** (1 / ticks))
          .force("link", force.forceLink(link))
          .force("charge", force.forceManyBody())
          .force("center", force.forceCenter())
          .stop()
          .tick(ticks);
      },
      positions: () => flat(g, dims, (v) => [nodes[v].x, nodes[v].y, nodes[v].z]),
    };
  });
}

/** Graphviz compiled to WebAssembly. It only speaks text: its reading and writing of it is timed. */
const graphviz = (engine: "circo" | "dot" | "fdp" | "neato" | "sfdp" | "twopi", given = "", clusters = false): Library => ({
  settings: `${engine}, ${clusters ? "a cluster per group, " : ""}${given ? `${given}, ` : ""}defaults; edges not routed; nodes 14 pt wide`,
  async load(dims) {
    const { Graphviz } = await import("@hpcc-js/wasm-graphviz");
    const gv = await Graphviz.load();
    return (g, seed) => {
      const text = dot(g, dims, seed, given, clusters);
      let out = "";
      return {
        run() {
          out = gv.layout(text, "dot", engine);
        },
        positions: () => dotPositions(g, dims, out),
      };
    };
  },
});

/** The nodes of each group. */
function membersOf(g: Graph): number[][] {
  return [...Map.groupBy(ids(g), (v) => g.groups?.[v] ?? 0).values()];
}

/** The graph in Graphviz's language, for its WebAssembly build and its own programs. */
export function dot(g: Graph, dims: number, seed: number, given = "", clusters = false): string {
  const size = SIZE / 72;
  const lines = links(g).map((e) => `${e.source}->${e.target}`);
  return `digraph { graph [splines="", start=${seed}, dim=${dims}, dimen=${dims}${given ? `, ${given}` : ""}]
node [shape=circle, fixedsize=true, width=${size}, height=${size}, label=""]
${clusters ? membersOf(g).map((members, i) => `subgraph cluster_${i} { ${members.join(";")} }`).join("\n") : ids(g).join(";")}
${lines.join("\n")}
}`;
}

/** The nodes' positions in Graphviz's `dot` output. */
export function dotPositions(g: Graph, dims: number, text: string): Float32Array {
  const at: number[][] = [];
  for (const [, node, pos] of text.matchAll(/^\s*(\d+)\s*\[[^\]]*?\bpos="([^"]+)"/gm)) at[+node] = pos.split(",").map(Number);
  return flat(g, dims, (v) => at[v]);
}

/** d3-hierarchy's own tree object, as every layout of it takes it. */
async function hierarchy(): Promise<{ tree: any; rooted(g: Graph): any }> {
  const { stratify, tree } = await import("d3-hierarchy");
  return {
    tree,
    rooted(g) {
      const parent = new Map(links(g).map((e) => [e.target, e.source]));
      return stratify<number>().id((v) => `${v}`).parentId((v) => parent.get(v)?.toString())(ids(g));
    },
  };
}

/** The positions of d3-hierarchy's nodes, each put in the plane by `at`. */
function hierarchyPositions(g: Graph, root: any, at: (x: number, y: number) => number[]): Float32Array {
  const placed: number[][] = [];
  root.each((v: any) => (placed[v.data] = at(v.x, v.y)));
  return flat(g, 2, (v) => placed[v]);
}

/** The square stage cytoscape.js lays out in: without a page it has none of its own. */
const STAGE = 1000;

interface CytoscapeMore {
  /** Makes the layout's options for a run with a budget. */
  options?: (iterations: number) => object;
  /** Puts the nodes of each group in a parent node. */
  groups?: boolean;
  /** Loads a layout that comes in a package of its own. */
  extension?: () => Promise<any>;
}

/** cytoscape.js without a page. */
const cytoscape = (name: string, settings: string, more: CytoscapeMore = {}): Library => ({
  settings: `${name}, ${settings}; without a page, stage ${STAGE} by ${STAGE}, nodes ${SIZE} wide`,
  async load() {
    const { default: create } = await import("cytoscape");
    if (more.extension) create.use((await more.extension()).default);
    return (g, seed, iterations) => {
      const rng = random(seed);
      const graph = create({
        headless: true,
        styleEnabled: true,
        style: [{ selector: "node", style: { width: SIZE, height: SIZE } }],
        elements: [
          ...(more.groups ? [...new Set(g.groups)].map((group) => ({ data: { id: `group ${group}` } })) : []),
          ...ids(g).map((v) => ({ data: { id: `${v}`, ...(more.groups && { parent: `group ${g.groups?.[v]}` }) }, position: { x: rng() * STAGE, y: rng() * STAGE } })),
          ...links(g).map((e, i) => ({ data: { id: `e${i}`, source: `${e.source}`, target: `${e.target}` } })),
        ],
        layout: { name: "preset" },
      });
      const boundingBox = { x1: 0, y1: 0, w: STAGE, h: STAGE };
      return {
        run: () => graph.layout({ name, animate: false, boundingBox, ...(iterations && more.options?.(iterations)) }).run(),
        positions: () =>
          flat(g, 2, (v) => {
            const { x, y } = graph.$id(`${v}`).position();
            return [x, y];
          }),
      };
    };
  },
});

const elk = (algorithm: string, given: Record<string, string> = {}): Library => ({
  settings: `${algorithm}, ${Object.entries(given).map(([k, v]) => `${k} ${v}, `).join("")}defaults, edge routing included; nodes 14 wide`,
  async load() {
    const { default: ELK } = await import("elkjs/lib/elk.bundled.js");
    const layout = new ELK();
    return (g, seed) => {
      const graph = {
        id: "root",
        layoutOptions: { "elk.algorithm": algorithm, "elk.randomSeed": `${seed}`, ...given },
        children: ids(g).map((v) => ({ id: `${v}`, width: SIZE, height: SIZE })),
        edges: links(g).map((e, i) => ({ id: `e${i}`, sources: [`${e.source}`], targets: [`${e.target}`] })),
      };
      let out: any;
      return {
        async run() {
          out = await layout.layout(graph);
        },
        positions: () => flat(g, 2, (v) => [out.children[v].x, out.children[v].y]),
      };
    };
  },
});

/** egraph's solvers from its PivotMDS start, as its documentation runs them; the start is timed with the solver. */
const egraph = (name: string, solver: (e: any, graph: any, options: any) => any): Library => ({
  settings: `${name} from PivotMDS, defaults`,
  async load(dims) {
    const e: any = await import("egraph");
    await e.default();
    const target = dims === 3 ? e.TargetKind.Layout3d : e.TargetKind.Layout2d;
    return (g, seed, iterations) => {
      const graph = e.Graph.fromEdgeList(g.nodes, g.edges);
      let layout: any;
      return {
        run() {
          layout = new e.PivotMds({ target, numPivots: Math.min(50, g.nodes), seed }).generate(graph);
          solver(e, graph, { target, seed, ...(iterations && { iterations }) }).run(layout);
        },
        positions: () => Float32Array.from(layout.coordsView()),
      };
    };
  },
});

/** The iterations FA2's documentation runs: the library has no default and no stop of its own. */
const FA2_ITERATIONS = 50;
/** cose's minTemp over its initialTemp, both at their defaults. */
const COSE_COOLED = 1 / 1000;
/** ngraph's own cap in its documentation, for a layout that never settles. */
const NGRAPH_STEPS = 10_000;

const FCOSE: CytoscapeMore = { extension: () => import("cytoscape-fcose") };

export const LIBRARIES: Record<string, Library> = {
  "kosmeo kosmeo": kosmeo("kosmeo"),
  "kosmeo classic": kosmeo("classic"),
  "kosmeo multilevel": kosmeo("multilevel"),
  "kosmeo stress": kosmeo("stress"),
  "kosmeo springs": kosmeo("springs"),
  "kosmeo layered": kosmeo("layered"),
  "kosmeo tree": kosmeo("tree"),
  "kosmeo plain tree": kosmeo("tree", PLAIN_TREE),
  "kosmeo radial": kosmeo("radial"),
  "kosmeo balloon": kosmeo("balloon"),
  "kosmeo circle": kosmeo("circle"),
  "kosmeo focus": kosmeo("focus"),
  "kosmeo grouped": kosmeo("grouped"),
  "d3-force": {
    settings: "link, many-body and centre forces, defaults, 300 ticks",
    load: () => d3(() => import("d3-force"), 2),
  },
  "d3-force-3d": {
    settings: "link, many-body and centre forces, defaults, 300 ticks",
    load: (dims) => d3(() => import("d3-force-3d"), dims),
  },
  "graphology ForceAtlas2": {
    settings: `inferSettings, ${FA2_ITERATIONS} iterations as documented (no default), random start in a square`,
    async load() {
      const { default: Graphology } = await import("graphology");
      const { default: fa2 } = await import("graphology-layout-forceatlas2");
      return (g, seed, iterations = FA2_ITERATIONS) => {
        const rng = random(seed);
        const graph = new Graphology({ type: "undirected" });
        for (const v of ids(g)) graph.addNode(v, { x: rng() * 1000, y: rng() * 1000 });
        for (const e of links(g)) graph.addEdge(e.source, e.target);
        const settings = fa2.inferSettings(graph);
        let at: any;
        return {
          run() {
            at = fa2(graph, { iterations, settings });
          },
          positions: () => flat(g, 2, (v) => [at[v].x, at[v].y]),
        };
      };
    },
  },
  ngraph: {
    settings: `defaults, to its own stop, at most ${NGRAPH_STEPS} steps as documented; its seed is fixed`,
    async load(dims) {
      const { default: createGraph } = await import("ngraph.graph");
      const { default: createLayout } = await import("ngraph.forcelayout");
      return (g, _seed, iterations) => {
        const graph = createGraph();
        for (const v of ids(g)) graph.addNode(v);
        for (const e of links(g)) graph.addLink(e.source, e.target);
        let layout: any;
        return {
          run() {
            layout = createLayout(graph, { dimensions: dims });
            for (let i = 0; i < (iterations ?? NGRAPH_STEPS); i++) if (layout.step() && !iterations) break;
          },
          positions: () =>
            flat(g, dims, (v) => {
              const p = layout.getNodePosition(v);
              return [p.x, p.y, p.z];
            }),
        };
      };
    },
  },
  "egraph ForceAtlas2": egraph("ForceAtlas2Solver", (e, graph, options) => new e.ForceAtlas2Solver(graph, options)),
  "egraph full SGD": egraph("SgdSolver.full", (e, graph, options) => e.SgdSolver.full(graph, options)),
  "egraph sparse SGD": egraph("SgdSolver.ortmannSparseStress", (e, graph, options) =>
    e.SgdSolver.ortmannSparseStress(graph, options)),
  WebCola: {
    settings: `defaults, link distance ${EDGE}, to its own stop`,
    async load() {
      const module: any = await import("webcola");
      const cola = module.Layout ? module : module.default;
      return (g) => {
        const nodes: any[] = ids(g).map(() => ({}));
        const layout = new cola.Layout().nodes(nodes).links(links(g)).linkDistance(EDGE);
        return {
          run: () => layout.start(),
          positions: () => flat(g, 2, (v) => [nodes[v].x, nodes[v].y]),
        };
      };
    },
  },
  "ELK stress": elk("stress", { "elk.stress.desiredEdgeLength": `${EDGE}` }),
  "ELK layered": elk("layered"),
  "ELK mrtree": elk("mrtree"),
  "Graphviz neato (WASM)": graphviz("neato"),
  "Graphviz neato without overlaps (WASM)": graphviz("neato", "overlap=false"),
  "Graphviz neato SGD (WASM)": graphviz("neato", "mode=sgd"),
  "Graphviz sfdp (WASM)": graphviz("sfdp"),
  "Graphviz fdp (WASM)": graphviz("fdp"),
  "Graphviz fdp with clusters (WASM)": graphviz("fdp", "", true),
  "Graphviz dot (WASM)": graphviz("dot"),
  "Graphviz twopi (WASM)": graphviz("twopi"),
  "Graphviz circo (WASM)": graphviz("circo"),
  "cytoscape.js circle": cytoscape("circle", "defaults"),
  "cytoscape.js fcose": cytoscape("fcose", "defaults; it takes no seed", FCOSE),
  "cytoscape.js fcose with groups": cytoscape("fcose", "a parent node per group, defaults; it takes no seed", {
    ...FCOSE,
    groups: true,
  }),
  "cytoscape.js concentric": cytoscape("concentric", "defaults: rings by degree"),
  "cytoscape.js cose": cytoscape("cose", "defaults, to its own stop, random start in the stage", {
    // Its cooling ends a run after 688 iterations whatever numIter says: with a budget it reaches minTemp at the last
    options: (iterations) => ({ numIter: iterations, coolingFactor: COSE_COOLED ** (1 / iterations) }),
  }),
  dagre: {
    settings: "defaults, edge routing included; nodes 14 wide",
    async load() {
      const dagre: any = await import("@dagrejs/dagre");
      const { Graph, layout } = dagre;
      return (g) => {
        const graph = new Graph().setGraph({}).setDefaultEdgeLabel(() => ({}));
        for (const v of ids(g)) graph.setNode(`${v}`, { width: SIZE, height: SIZE });
        for (const e of links(g)) graph.setEdge(`${e.source}`, `${e.target}`);
        return {
          run: () => layout(graph),
          positions: () =>
            flat(g, 2, (v) => {
              const p = graph.node(`${v}`);
              return [p.x, p.y];
            }),
        };
      };
    },
  },
  "d3-hierarchy tree": {
    settings: `tree (Buchheim), nodeSize [28, ${EDGE}], defaults`,
    async load() {
      const { tree, rooted } = await hierarchy();
      return (g) => {
        const root = rooted(g);
        return {
          run: () => tree().nodeSize([2 * SIZE, EDGE])(root),
          positions: () => hierarchyPositions(g, root, (x, y) => [x, y]),
        };
      };
    },
  },
  "d3-hierarchy radial tree": {
    settings: `tree (Buchheim) with the size and separation its documentation gives for a radial tree, rings ${EDGE} apart`,
    async load() {
      const { tree, rooted } = await hierarchy();
      return (g) => {
        const root = rooted(g);
        return {
          run: () =>
            tree()
              .size([2 * Math.PI, EDGE * root.height])
              .separation((a: any, b: any) => (a.parent === b.parent ? 1 : 2) / a.depth)(root),
          // It returns an angle and a radius
          positions: () => hierarchyPositions(g, root, (angle, radius) => [radius * Math.sin(angle), -radius * Math.cos(angle)]),
        };
      };
    },
  },
};
