import { act, cleanup, render } from "@testing-library/react";
import { MultiDirectedGraph } from "graphology";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CategoryProvider, GraphView, ThemeProvider, type GraphData } from "../../src/index.js";
import { ENGINE_IDLE_MS, engineTween, holdEngine, layoutPositions, startEngineLayout } from "../../src/graph/layout.js";
import type { EngineRequest } from "../../src/graph/engine-run.js";
import { MAIN_SLICE_MS } from "../../src/graph/engine-main.js";

// Stand-ins for the two engine workers: each says it is ready (the WASM one refuses while `refuse.wasm` is set, as on a
// page without 'wasm-unsafe-eval'), and records what it is sent and whether it was ended
type Fake = {
  build: "wasm" | "js";
  sent: unknown[];
  ended: boolean;
  onmessage: ((e: { data: unknown }) => void) | null;
  /** The error listeners: a worker the page refused reports there. */
  errors: (() => void)[];
};
const workers = vi.hoisted(() => [] as Fake[]);
const refuse = vi.hoisted(() => ({ wasm: false }));
// While `held`, a worker's first answer (ready or refused) waits in `pending` until the test sends it
const answers = vi.hoisted(() => ({ held: false, pending: [] as (() => void)[] }));
const fakeWorker = vi.hoisted(
  () => (build: "wasm" | "js") =>
    class {
      build = build;
      sent: unknown[] = [];
      ended = false;
      onmessage: ((e: { data: unknown }) => void) | null = null;
      listeners: ((e: { data: unknown }) => void)[] = [];
      errors: (() => void)[] = [];
      constructor() {
        workers.push(this as unknown as Fake);
        const answer = build === "wasm" && refuse.wasm ? { refused: "CompileError: WebAssembly refused" } : { ready: build };
        // As a real worker's message: to the listeners, then to onmessage
        const say = () => {
          this.listeners.forEach((l) => l({ data: answer }));
          this.onmessage?.({ data: answer });
        };
        if (answers.held) answers.pending.push(say);
        else queueMicrotask(say);
      }
      postMessage(message: unknown) {
        this.sent.push(message);
      }
      terminate() {
        this.ended = true;
      }
      addEventListener(type: string, listener: (e: { data: unknown }) => void) {
        if (type === "message") this.listeners.push(listener);
        if (type === "error") this.errors.push(listener as () => void);
      }
      removeEventListener(type: string, listener: (e: { data: unknown }) => void) {
        this.listeners = this.listeners.filter((l) => l !== listener);
      }
    },
);
vi.mock("../../src/graph/engine-wasm.js", () => ({ default: fakeWorker("wasm") }));
vi.mock("../../src/graph/engine-js.js", () => ({ default: fakeWorker("js") }));
// kosmeo's entry, for a layout on this thread: each Layout, with its options; done at its first step, its result every
// node at (1, 2). `hold`: a run is never done, each step's positions (3, 4 for every node), until the cap or a stop
const here = vi.hoisted(() => ({
  runs: [] as { nodeCount: number; options: Record<string, unknown> }[],
  hold: false,
  steps: 0,
  // finish() calls: the time limit ended the run early
  finished: 0,
  hidden: null as unknown,
  // The pauses between slices, each released by the test (scheduler.yield below)
  pauses: [] as (() => void)[],
  // Each step() call's batch, 0 for a pause between slices, and a clock each call moves by its batch's cost (read as
  // performance.now while a test stubs it); the engine a Layout says it runs
  batches: [] as number[],
  clock: 0,
  cost: ((): number => 0) as (call: number) => number,
  engine: "force" as "force" | "energy" | "layered",
}));
vi.mock("kosmeo/asset", () => {
  class Options {
    free() {}
  }
  for (const name of [
    "measures",
    "previous",
    "pinned",
    "anchor",
    "project",
    "pushCap",
    "moveKind",
    "types",
    "nodeType",
    "edgeType",
    "hide",
    "dials",
    "treeStyle",
  ]) {
    Object.defineProperty(Options.prototype, name, { value: undefined, writable: true });
  }
  class Layout {
    n: number;
    constructor(nodeCount: number, _edges: unknown, options: Record<string, unknown>) {
      this.n = nodeCount;
      here.runs.push({ nodeCount, options: { ...options } });
    }
    get engine() {
      return here.engine;
    }
    step(batch = 1) {
      here.batches.push(batch);
      here.clock += batch * here.cost(here.batches.filter((b) => b > 0).length);
      here.steps++;
      return !here.hold;
    }
    progress() {
      return { fraction: 0, iterations: here.steps, expectedIterations: null, level: 0, levels: 1 };
    }
    positions() {
      return new Float32Array(this.n * 2).map((_, i) => (i % 2 === 0 ? 3 : 4));
    }
    finish() {
      here.finished++;
    }
    result() {
      const n = this.n;
      const positions = new Float32Array(n * 2).map((_, i) => (i % 2 === 0 ? 1 : 2));
      return { positions, layer: new Int8Array(n), opacity: new Float32Array(n).fill(1), derived: new Uint32Array(), hidden: here.hidden, free() {} };
    }
    free() {}
  }
  return { default: async () => {}, backend: () => "wasm", Options, Layout };
});

/** Lets the main thread's held run take its next slice. */
async function slice() {
  act(() => here.pauses.splice(0).forEach((go) => go()));
  await settle();
}

beforeEach(() => {
  // The engine runs only where workers exist: jsdom has none
  vi.stubGlobal("Worker", class {});
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  vi.stubGlobal("scheduler", { yield: () => new Promise<void>((go) => void (here.batches.push(0), here.pauses.push(go))) });
});
afterEach(() => {
  cleanup();
  // Every test lets go of the engine: the page's worker ends, so the next test starts without one
  vi.advanceTimersByTime(ENGINE_IDLE_MS);
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  workers.length = 0;
  refuse.wasm = false;
  answers.held = false;
  answers.pending.length = 0;
  here.runs.length = 0;
  here.hold = false;
  here.finished = 0;
  here.steps = 0;
  here.hidden = null;
  here.pauses.length = 0;
  here.batches.length = 0;
  here.clock = 0;
  here.cost = () => 0;
  here.engine = "force";
});

/** Lets the lazily loaded worker chunk arrive and the worker say it is ready. */
async function settle() {
  await vi.dynamicImportSettled();
  for (let i = 0; i < 20; i++) await Promise.resolve();
}

const live = () => workers.filter((w) => !w.ended);

function chain(n: number): MultiDirectedGraph {
  const graph = new MultiDirectedGraph();
  for (let i = 0; i < n; i++) graph.addNode(`n${i}`, { x: i, y: 0, size: 5 });
  for (let i = 1; i < n; i++) graph.addEdge(`n${i - 1}`, `n${i}`);
  return graph;
}

/** The worker's last request, and the answer that ends its run. */
function finish(worker: Fake, n: number) {
  const request = worker.sent[worker.sent.length - 1] as EngineRequest;
  act(() => worker.onmessage!({ data: { positions: new Float32Array(n * 2), done: true, converged: true } }));
  return request;
}

describe("the page's engine worker", () => {
  it("is one worker for every view that holds it, ended the idle grace after the last lets go", async () => {
    const a = holdEngine();
    const b = holdEngine();
    await settle();
    expect(workers).toHaveLength(1);
    a();
    b();
    vi.advanceTimersByTime(ENGINE_IDLE_MS - 1);
    expect(live()).toHaveLength(1);
    vi.advanceTimersByTime(1);
    await settle();
    expect(live()).toHaveLength(0);
  });

  it("stays warm for a view that holds it again within the grace", async () => {
    holdEngine()();
    await settle();
    vi.advanceTimersByTime(ENGINE_IDLE_MS / 2);
    const again = holdEngine();
    vi.advanceTimersByTime(ENGINE_IDLE_MS);
    await settle();
    expect(workers).toHaveLength(1);
    expect(live()).toHaveLength(1);
    again();
  });

  it("ends when the last graph view with a kosmeo layout unmounts", async () => {
    const result: GraphData = { nodes: [{ id: "a", labels: [], properties: {} }], edges: [] };
    const view = (
      <ThemeProvider>
        <CategoryProvider>
          <GraphView nodes={result.nodes} edges={result.edges} layout="classic" />
          <GraphView nodes={result.nodes} edges={result.edges} layout="classic" />
        </CategoryProvider>
      </ThemeProvider>
    );
    const { unmount } = render(view);
    await settle();
    expect(workers).toHaveLength(1);
    unmount();
    expect(live()).toHaveLength(1);
    vi.advanceTimersByTime(ENGINE_IDLE_MS);
    await settle();
    expect(live()).toHaveLength(0);
  });

  it("starts as a view with a kosmeo layout mounts, before its first result, so the first layout finds it loaded", async () => {
    render(
      <ThemeProvider>
        <CategoryProvider>
          <GraphView placeholder={<p>Running</p>} layout="classic" />
        </CategoryProvider>
      </ThemeProvider>,
    );
    await settle();
    expect(live()).toHaveLength(1);
  });

  it("is not loaded by a page that never lays a graph out with kosmeo", async () => {
    const result: GraphData = { nodes: [{ id: "a", labels: [], properties: {} }], edges: [] };
    render(
      <ThemeProvider>
        <CategoryProvider>
          <GraphView nodes={result.nodes} edges={result.edges} layout="circular" />
        </CategoryProvider>
      </ThemeProvider>,
    );
    await settle();
    expect(workers).toHaveLength(0);
  });

  it("runs a layout on the held worker and keeps it when the run finishes; a stopped run ends it and starts another", async () => {
    const release = holdEngine();
    const graph = chain(4);
    startEngineLayout(graph, "classic", () => {});
    await settle();
    finish(workers[0], 4);
    expect(workers[0].ended).toBe(false);
    const run = startEngineLayout(graph, "classic", () => {});
    await settle();
    expect(workers).toHaveLength(1);
    run.stop();
    await settle();
    expect(workers[0].ended).toBe(true);
    expect(live()).toHaveLength(1);
    release();
  });
});

describe("the positions kosmeo hands back", () => {
  it("are the final ones, also when a progress frame was still to be drawn", async () => {
    const graph = chain(2);
    startEngineLayout(graph, "classic", () => {});
    await settle();
    const worker = workers[0];
    // Progress arrives, its frame not drawn yet, then the final positions
    act(() => worker.onmessage!({ data: { positions: new Float32Array([9, 9, 9, 9]), done: false } }));
    act(() => worker.onmessage!({ data: { positions: new Float32Array([1, 2, 3, 4]), done: true, converged: true } }));
    expect(graph.mapNodes((_id, { x, y }) => [x, y])).toEqual([
      [1, 2],
      [3, 4],
    ]);
  });

  it("move the nodes in place, in one update the renderer hears, and leave a fixed node where it is", async () => {
    const graph = chain(3);
    graph.setNodeAttribute("n1", "fixed", true);
    const before = graph.mapNodes((_id, attrs) => attrs);
    const updates: unknown[] = [];
    graph.on("eachNodeAttributesUpdated", (e) => updates.push(e));
    startEngineLayout(graph, "classic", () => {});
    await settle();
    act(() => workers[0].onmessage!({ data: { positions: Float32Array.of(1, 2, 3, 4, 5, 6), done: true, converged: true } }));
    expect(graph.mapNodes((_id, { x, y }) => [x, y])).toEqual([
      [1, 2],
      [1, 0],
      [5, 6],
    ]);
    // The same attribute objects, so the other attributes stay as they were
    expect(graph.mapNodes((_id, attrs) => attrs).every((attrs, i) => attrs === before[i] && attrs.size === 5)).toBe(true);
    expect(updates).toEqual([{ hints: { attributes: ["x", "y"] } }]);
  });

  describe("after a drawn frame", () => {
    // Animation frames run when the test says, at the time it sets
    let queued: FrameRequestCallback[] = [];
    let now = 0;
    const frame = (at: number) => {
      now = at;
      act(() => queued.splice(0).forEach((f) => f(at)));
    };
    beforeEach(() => {
      queued = [];
      now = 0;
      vi.stubGlobal("requestAnimationFrame", (f: FrameRequestCallback) => queued.push(f));
      vi.stubGlobal("cancelAnimationFrame", () => {});
      vi.spyOn(performance, "now").mockImplementation(() => now);
    });
    afterEach(() => {
      vi.unstubAllGlobals();
      vi.restoreAllMocks();
      engineTween.ms = 160;
    });
    const positions = (graph: MultiDirectedGraph) => graph.mapNodes((_id, { x, y }) => [x, y]);
    it("are swapped in at once above engineTween.maxNodes (9,001 nodes)", async () => {
      const graph = chain(9001);
      const stopped = vi.fn();
      startEngineLayout(graph, "classic", stopped);
      await settle();
      act(() => workers[0].onmessage!({ data: { positions: new Float32Array(9001 * 2), done: false } }));
      frame(0);
      act(() => workers[0].onmessage!({ data: { positions: new Float32Array(9001 * 2).fill(7), done: true, converged: true } }));
      expect(graph.everyNode((_id, { x, y }) => x === 7 && y === 7)).toBe(true);
      expect(stopped).toHaveBeenCalledOnce();
      expect(queued).toEqual([]);
    });

    /** A run whose progress frame [0, 0, 10, 10] is drawn, then its final positions [100, 0, 10, 110] arrive. */
    async function drawnThenDone() {
      const graph = chain(2);
      const stopped = vi.fn();
      const run = startEngineLayout(graph, "classic", stopped);
      await settle();
      act(() => workers[0].onmessage!({ data: { positions: Float32Array.of(0, 0, 10, 10), done: false } }));
      frame(0);
      act(() => workers[0].onmessage!({ data: { positions: Float32Array.of(100, 0, 10, 110), done: true, converged: true } }));
      return { graph, stopped, run };
    }

    it("ease from the drawn frame to the final positions over engineTween.ms, then stop", async () => {
      const { graph, stopped } = await drawnThenDone();
      expect(positions(graph)).toEqual([
        [0, 0],
        [10, 10],
      ]);
      frame(80);
      // Half the time, eased out: 1 - 0.5^3 of the way
      expect(positions(graph)).toEqual([
        [87.5, 0],
        [10, 97.5],
      ]);
      expect(stopped).not.toHaveBeenCalled();
      frame(160);
      expect(positions(graph)).toEqual([
        [100, 0],
        [10, 110],
      ]);
      expect(stopped).toHaveBeenCalledOnce();
    });

    it("write the final positions when stopped on the way", async () => {
      const { graph, stopped, run } = await drawnThenDone();
      frame(40);
      run.stop();
      expect(positions(graph)).toEqual([
        [100, 0],
        [10, 110],
      ]);
      expect(stopped).toHaveBeenCalledOnce();
    });

    it("are the final ones at once with engineTween.ms 0, or under reduced motion", async () => {
      engineTween.ms = 0;
      const first = await drawnThenDone();
      expect(positions(first.graph)).toEqual([
        [100, 0],
        [10, 110],
      ]);
      expect(first.stopped).toHaveBeenCalledOnce();
      engineTween.ms = 160;
      vi.stubGlobal("matchMedia", () => ({ matches: true }));
      const second = await drawnThenDone();
      expect(positions(second.graph)).toEqual([
        [100, 0],
        [10, 110],
      ]);
    });
  });
});

describe("layoutPositions", () => {
  const sample: GraphData = {
    nodes: ["a", "b", "c"].map((id) => ({ id, labels: [], properties: {} })),
    edges: [
      { id: "e1", type: "R", source: "a", target: "b", properties: {} },
      { id: "e2", type: "R", source: "b", target: "c", properties: {} },
    ],
  };

  it("resolves to each node's position by id, from the preset and options asked for", async () => {
    const placed = layoutPositions(sample, "multilevel", { seed: 3 });
    await settle();
    const request = workers[0].sent.at(-1) as EngineRequest;
    expect(request.preset).toBe("multilevel");
    expect(request.options).toEqual({ seed: 3 });
    expect([...request.edges]).toEqual([0, 1, 1, 2]);
    act(() => workers[0].onmessage!({ data: { positions: Float32Array.of(1, 2, 3, 4, 5, 6), done: true, converged: true } }));
    expect(await placed).toEqual(
      new Map([
        ["a", { x: 1, y: 2 }],
        ["b", { x: 3, y: 4 }],
        ["c", { x: 5, y: 6 }],
      ]),
    );
  });

  it("lays out with classic by default, and resolves a single node at once at (0, 0)", async () => {
    void layoutPositions(sample);
    await settle();
    expect((workers[0].sent.at(-1) as EngineRequest).preset).toBe("classic");
    expect(await layoutPositions({ ...sample, nodes: sample.nodes.slice(0, 1), edges: [] })).toEqual(new Map([["a", { x: 0, y: 0 }]]));
  });
});

describe("the request kosmeo gets", () => {
  it("from scratch: the preset, the sizes, no warm start", async () => {
    const graph = chain(3);
    startEngineLayout(graph, "multilevel", () => {});
    await settle();
    const request = finish(workers[0], 3);
    expect(request.preset).toBe("multilevel");
    expect([...request.size]).toEqual([5, 5, 5]);
    expect([...request.edges]).toEqual([0, 1, 1, 2]);
    expect(request.previous).toBeNull();
    expect(request.pinned).toBeNull();
    expect(request.anchor).toBeNull();
  });

  it("an expansion: classic, the kept positions with NaN for the new node, the kept pinned, the anchor's index", async () => {
    const graph = chain(4);
    const previous = new Map([
      ["n0", { x: 1, y: 2 }],
      ["n1", { x: 3, y: 4 }],
      ["n2", { x: 5, y: 6 }],
    ]);
    startEngineLayout(graph, "multilevel", () => {}, undefined, {}, undefined, null, {
      previous,
      pinned: new Set(previous.keys()),
      anchor: "n2",
    });
    await settle();
    const request = finish(workers[0], 4);
    expect(request.preset).toBe("classic");
    expect(request.place).toBeUndefined();
    expect([...request.previous!].slice(0, 6)).toEqual([1, 2, 3, 4, 5, 6]);
    expect([...request.previous!].slice(6).every(Number.isNaN)).toBe(true);
    expect([...request.pinned!]).toEqual([1, 1, 1, 0]);
    expect(request.anchor).toBe(2);
  });

  it("an expansion that places only the new nodes: place new, and the pins alone pinned", async () => {
    const graph = chain(3);
    const previous = new Map([
      ["n0", { x: 1, y: 2 }],
      ["n1", { x: 3, y: 4 }],
    ]);
    startEngineLayout(graph, "stress", () => {}, undefined, {}, undefined, null, { previous, pinned: new Set(["n0"]), anchor: "n1", placeNew: true });
    await settle();
    const request = finish(workers[0], 3);
    expect(request).toMatchObject({ preset: "classic", place: "new", anchor: 1 });
    expect([...request.pinned!]).toEqual([1, 0, 0]);
  });

  it("located nodes under a preset that holds them: that preset, with them pinned and no place new", async () => {
    const graph = chain(3);
    const previous = new Map([
      ["n0", { x: 1, y: 2 }],
      ["n1", { x: 3, y: 4 }],
    ]);
    startEngineLayout(graph, "multilevel", () => {}, undefined, {}, undefined, null, { previous, pinned: new Set(previous.keys()), anchor: null, holds: true });
    await settle();
    const request = finish(workers[0], 3);
    expect(request.preset).toBe("multilevel");
    expect(request.place).toBeUndefined();
    expect([...request.pinned!]).toEqual([1, 1, 0]);
  });

  it("the frame the view is drawn in, so kosmeo spaces the nodes for it", async () => {
    const graph = chain(3);
    startEngineLayout(graph, "classic", () => {}, undefined, {}, undefined, [640, 400]);
    await settle();
    expect(finish(workers[0], 3).frame).toEqual([640, 400]);
  });

  it("with hide: the type names, each node's label and edge's type as indices, and kosmeo's layers back", async () => {
    const graph = new MultiDirectedGraph();
    graph.addNode("a", { x: 0, y: 0, size: 5, category: "Person" });
    graph.addNode("b", { x: 1, y: 0, size: 5, category: "City" });
    graph.addNode("c", { x: 2, y: 0, size: 5 });
    graph.addEdge("a", "b", { relType: "LIVES_IN" });
    graph.addEdge("a", "c", { relType: "KNOWS" });
    const got: unknown[] = [];
    startEngineLayout(graph, "classic", () => {}, undefined, {}, undefined, null, null, { hide: { node: "City" }, onLayers: (d) => got.push(d) });
    await settle();
    const request = workers[0].sent[0] as EngineRequest;
    expect(request.hide).toEqual({ node: "City" });
    expect(request.types).toEqual(["Person", "City", "", "LIVES_IN", "KNOWS"]);
    expect([...request.nodeType!]).toEqual([0, 1, 2]);
    expect([...request.edgeType!]).toEqual([3, 4]);
    const layers = { layer: Int8Array.of(0, -1, 0), opacity: Float32Array.of(1, 0.25, 1), derived: new Uint32Array(), hidden: null };
    act(() => workers[0].onmessage!({ data: { positions: new Float32Array(6), done: true, converged: true, layers } }));
    expect(got).toEqual([layers]);

    // Without hide: a layout on one layer, as before
    startEngineLayout(chain(3), "classic", () => {});
    await settle();
    expect(finish(workers[0], 3).hide).toBeUndefined();
  });

  it("a change of the hidden type: the view's own preset from where the nodes are, with kosmeo's hide move cap", async () => {
    const graph = chain(3);
    const previous = new Map(graph.mapNodes((id, { x, y }) => [id, { x, y }] as const));
    const layers = { hide: "auto" as const, onLayers: () => {} };
    startEngineLayout(graph, "stress", () => {}, undefined, {}, undefined, null, { previous, pinned: new Set(), anchor: null, hideMove: true }, layers);
    await settle();
    const request = finish(workers[0], 3);
    expect(request.preset).toBe("stress");
    expect(request.moveKind).toBe("hide");
    expect([...request.previous!]).toEqual([0, 0, 1, 0, 2, 0]);
    // An expansion or edit stays on classic, with kosmeo's own move cap
    startEngineLayout(chain(3), "stress", () => {}, undefined, {}, undefined, null, { previous, pinned: new Set(), anchor: null }, layers);
    await settle();
    const edit = finish(workers[0], 3);
    expect(edit.preset).toBe("classic");
    expect(edit.moveKind).toBeUndefined();
  });

  it("the app's kosmeo options, as given", async () => {
    startEngineLayout(chain(3), "classic", () => {}, undefined, {}, undefined, null, null, null, { leafStacking: "off", compactness: 0.5 } as never);
    await settle();
    expect(finish(workers[0], 3).options).toEqual({ leafStacking: "off", compactness: 0.5 });
    startEngineLayout(chain(3), "classic", () => {});
    await settle();
    expect(finish(workers[0], 3).options).toBeUndefined();
  });

  it("the graph's own edges only: a lower layer's derived (dashed) edges are drawn, never laid out", async () => {
    const graph = chain(3);
    graph.addEdgeWithKey("derived:n0>n2~n1", "n0", "n2", { derived: true, relType: "" });
    startEngineLayout(graph, "classic", () => {}, undefined, {}, undefined, null, null, { hide: "auto", onLayers: () => {} });
    await settle();
    const request = finish(workers[0], 3);
    expect([...request.edges]).toEqual([0, 1, 1, 2]);
    expect(request.edgeType).toHaveLength(2);
  });

  it("an edit: the positions, only the pins pinned, no anchor", async () => {
    const graph = chain(3);
    const previous = new Map([
      ["n0", { x: 0, y: 0 }],
      ["n1", { x: 1, y: 0 }],
      ["n2", { x: 2, y: 0 }],
    ]);
    startEngineLayout(graph, "classic", () => {}, undefined, {}, undefined, null, { previous, pinned: new Set(["n1"]), anchor: null });
    await settle();
    const request = finish(workers[0], 3);
    expect([...request.pinned!]).toEqual([0, 1, 0]);
    expect(request.anchor).toBeNull();
    expect([...request.previous!]).toEqual([0, 0, 1, 0, 2, 0]);
  });
});

// Last: once a page refuses WebAssembly, the module remembers it for every later run
describe("a page that refuses WebAssembly", () => {
  it("goes to a worker that is there before it says its build loaded; refused then, again to the JS build's", async () => {
    // A fresh module: no refusal from an earlier test
    vi.resetModules();
    const fresh = await import("../../src/graph/layout.js");
    refuse.wasm = true;
    answers.held = true;
    const release = fresh.holdEngine();
    await settle();
    expect(workers.map((w) => w.build)).toEqual(["wasm"]);
    let stopped = 0;
    fresh.startEngineLayout(chain(3), "classic", () => void stopped++);
    // At once, without waiting for the worker's answer
    expect(workers[0].sent).toHaveLength(1);
    answers.held = false;
    act(() => answers.pending.splice(0).forEach((say) => say()));
    await settle();
    expect(workers.map((w) => [w.build, w.ended])).toEqual([
      ["wasm", true],
      ["js", false],
    ]);
    // The same request, built again: the first one's buffers went to the WASM worker
    const request = workers[1].sent[0] as EngineRequest;
    expect([...request.edges]).toEqual([0, 1, 1, 2]);
    expect(request.size).toHaveLength(3);
    act(() => workers[1].onmessage!({ data: { positions: new Float32Array(6), done: true, converged: true } }));
    expect(stopped).toBe(1);
    release();
  });

  it("lays the graph out on the JS build's worker, loaded only then, never on the earlier engine", async () => {
    refuse.wasm = true;
    const graph = chain(2);
    let stopped = 0;
    startEngineLayout(graph, "classic", () => void stopped++);
    await settle();
    expect(workers.map((w) => [w.build, w.ended])).toEqual([
      ["wasm", true],
      ["js", false],
    ]);
    const request = finish(workers[1], 2);
    expect(request.preset).toBe("classic");
    expect(stopped).toBe(1);
  });
});

describe("a layout kosmeo refuses", () => {
  const refusal = { error: "stress takes at most 3 nodes", code: "TooLarge", detail: { limit: 3 } };

  it("runs again as classic with the view's own settings, then on a circle, each said, and stops once", async () => {
    const graph = chain(4);
    const said: unknown[] = [];
    let stopped = 0;
    startEngineLayout(graph, "stress", () => void stopped++, undefined, { onFallback: (f) => void said.push(f) }, undefined, null, null, null, {
      leafStacking: "off",
    });
    await settle();
    const worker = live()[0];
    expect((worker.sent[0] as EngineRequest).options).toEqual({ leafStacking: "off" });
    act(() => worker.onmessage!({ data: refusal }));
    // The same worker, the same graph: classic, without the app's options
    const again = worker.sent[1] as EngineRequest;
    expect(again.preset).toBe("classic");
    expect(again.options).toBeUndefined();
    expect([...again.edges]).toEqual([0, 1, 1, 2, 2, 3]);
    expect(said).toEqual([{ preset: "stress", ran: "classic", ...refusal }]);
    expect(stopped).toBe(0);
    act(() => worker.onmessage!({ data: { error: "this kosmeo build has no hide option" } }));
    expect(said[1]).toEqual({ preset: "classic", ran: "circular", error: "this kosmeo build has no hide option" });
    expect(worker.sent).toHaveLength(2);
    expect(stopped).toBe(1);
    // On one circle: every node as far from the origin
    const radii = graph.mapNodes((_id, attrs) => Math.hypot(attrs.x, attrs.y));
    for (const r of radii) expect(r).toBeCloseTo(radii[0], 5);
  });

  it("a run that fails once started (a panic in kosmeo's build) falls back the same way, said to the app", async () => {
    const said: unknown[] = [];
    startEngineLayout(chain(3), "stress", () => {}, undefined, { onFallback: (f) => void said.push(f) });
    await settle();
    const worker = live()[0];
    act(() => worker.onmessage!({ data: { positions: new Float32Array(6), done: false } }));
    act(() => worker.onmessage!({ data: { error: "RuntimeError: unreachable" } }));
    expect(said).toEqual([{ preset: "stress", ran: "classic", error: "RuntimeError: unreachable" }]);
    expect((worker.sent[1] as EngineRequest).preset).toBe("classic");
  });

  it("a preset that takes no frame at this size (focus and grouped from 1,000 nodes) runs again without one, no fallback said", async () => {
    const said: unknown[] = [];
    startEngineLayout(chain(3), "focus", () => {}, undefined, { onFallback: (f) => void said.push(f) }, undefined, [800, 500]);
    await settle();
    const worker = live()[0];
    expect((worker.sent[0] as EngineRequest).frame).toEqual([800, 500]);
    const noFrame = { error: "`frame` isn't supported by the focus layout yet", code: "Unsupported", detail: { option: "frame", layout: "focus" } };
    act(() => worker.onmessage!({ data: noFrame }));
    const again = worker.sent[1] as EngineRequest;
    expect(again.preset).toBe("focus");
    expect(again.frame).toBeNull();
    expect(said).toEqual([]);
    // A second refusal is one of the preset itself: the usual fallback, classic with the view's own settings, frame too
    act(() => worker.onmessage!({ data: refusal }));
    expect((worker.sent[2] as EngineRequest).preset).toBe("classic");
    expect((worker.sent[2] as EngineRequest).frame).toEqual([800, 500]);
    expect(said).toEqual([{ preset: "focus", ran: "classic", ...refusal }]);
  });

  it("a GPU the app asked for and isn't there: the same layout without one, the app's other options kept, no fallback said", async () => {
    const said: unknown[] = [];
    const options = { device: "gpu", gravity: 3 } as const;
    startEngineLayout(chain(3), "stress", () => {}, undefined, { onFallback: (f) => void said.push(f) }, undefined, [800, 500], null, null, options);
    await settle();
    const worker = live()[0];
    expect((worker.sent[0] as EngineRequest).options).toEqual(options);
    const noGpu = { error: 'device "gpu": no WebGPU adapter here that runs kosmeo', code: "Unsupported", detail: { option: "device", layout: "stress" } };
    act(() => worker.onmessage!({ data: noGpu }));
    const again = worker.sent[1] as EngineRequest;
    expect(again).toMatchObject({ preset: "stress", options: { device: "auto", gravity: 3 }, frame: [800, 500] });
    expect(said).toEqual([]);
    // Refused once more, it is the preset's own: the usual fallback
    act(() => worker.onmessage!({ data: noGpu }));
    expect((worker.sent[2] as EngineRequest).preset).toBe("classic");
    expect(said).toHaveLength(1);
  });

  it("each run keeps its own timing; one that fell back has none, as its time is classic's", async () => {
    const timing = { backend: "wasm", received: 0, init: 0, setup: 0, steps: 0, progress: 0, result: 0, sent: 0 };
    const first = startEngineLayout(chain(3), "stress", () => {});
    await settle();
    expect(first.timing!()).toBeNull();
    act(() => live()[0].onmessage!({ data: { positions: new Float32Array(6), done: true, converged: true, timing } }));
    expect(first.timing!()).toMatchObject({ backend: "wasm" });
    const second = startEngineLayout(chain(3), "stress", () => {});
    await settle();
    const worker = live()[0];
    act(() => worker.onmessage!({ data: refusal }));
    act(() => worker.onmessage!({ data: { positions: new Float32Array(6), done: true, converged: true, timing } }));
    expect(second.timing!()).toBeNull();
    // The first run's own, still
    expect(first.timing!()).toMatchObject({ backend: "wasm" });
  });

  it("goes to the circle at once when classic with the view's own settings is what was refused", async () => {
    const said: { ran: string }[] = [];
    let stopped = 0;
    startEngineLayout(chain(3), "classic", () => void stopped++, undefined, { onFallback: (f) => void said.push(f) });
    await settle();
    const worker = live()[0];
    act(() => worker.onmessage!({ data: refusal }));
    expect(said.map((f) => f.ran)).toEqual(["circular"]);
    expect(worker.sent).toHaveLength(1);
    expect(stopped).toBe(1);
  });
});

describe("a worker slow to load", () => {
  afterEach(() => {
    answers.held = false;
    answers.pending.length = 0;
  });

  it("still lays the graph out when its build is ready after the cap and its grace: the guard counts from ready", async () => {
    answers.held = true;
    const graph = chain(3);
    let stopped = 0;
    startEngineLayout(graph, "classic", () => void stopped++, 100);
    await settle();
    const worker = workers[0];
    expect(worker.sent).toHaveLength(1);
    // Well past the cap and the grace from the call, the build still loading
    vi.advanceTimersByTime(5000);
    expect(stopped).toBe(0);
    act(() => answers.pending.splice(0).forEach((say) => say()));
    await settle();
    act(() => worker.onmessage!({ data: { positions: new Float32Array(6).fill(7), done: true, converged: true } }));
    expect(stopped).toBe(1);
    expect(graph.getNodeAttribute("n0", "x")).toBe(7);
  });

  it("stops a run whose engine, once the layout started, says nothing past the cap and its grace", async () => {
    answers.held = true;
    let stopped = 0;
    startEngineLayout(chain(3), "classic", () => void stopped++, 100);
    await settle();
    act(() => answers.pending.splice(0).forEach((say) => say()));
    await settle();
    act(() => workers[0].onmessage!({ data: { canDrag: false } }));
    vi.advanceTimersByTime(1099);
    expect(stopped).toBe(0);
    vi.advanceTimersByTime(1);
    expect(stopped).toBe(1);
  });

  it("stops a run whose engine, once ready, never starts the layout: past the cap, its grace and 30 s for the build", async () => {
    answers.held = true;
    let stopped = 0;
    startEngineLayout(chain(3), "classic", () => void stopped++, 100);
    await settle();
    act(() => answers.pending.splice(0).forEach((say) => say()));
    await settle();
    vi.advanceTimersByTime(100 + 1000 + 30_000 - 1);
    expect(stopped).toBe(0);
    vi.advanceTimersByTime(1);
    expect(stopped).toBe(1);
  });

  it("waits for a build longer than the cap and its grace: the guard counts from the layout's start", async () => {
    answers.held = true;
    const graph = chain(3);
    let stopped = 0;
    startEngineLayout(graph, "classic", () => void stopped++, 100);
    await settle();
    act(() => answers.pending.splice(0).forEach((say) => say()));
    await settle();
    // kosmeo builds the layout (seconds on a large graph), which the time limit does not bound
    vi.advanceTimersByTime(5000);
    expect(stopped).toBe(0);
    act(() => workers[0].onmessage!({ data: { canDrag: false } }));
    vi.advanceTimersByTime(500);
    act(() => workers[0].onmessage!({ data: { positions: new Float32Array(6).fill(7), done: true, converged: true } }));
    expect(stopped).toBe(1);
    expect(graph.getNodeAttribute("n0", "x")).toBe(7);
  });

  it("waits for kosmeo's finish once the worker says it finishes, and keeps where the limit stopped it", async () => {
    answers.held = true;
    const graph = chain(3);
    let stopped = 0;
    const before = performance.now();
    const run = startEngineLayout(graph, "classic", () => void stopped++, 100);
    await settle();
    act(() => answers.pending.splice(0).forEach((say) => say()));
    await settle();
    expect(run.ran!(performance.now())).toBeNull();
    act(() => workers[0].onmessage!({ data: { canDrag: false } }));
    vi.advanceTimersByTime(100);
    act(() => workers[0].onmessage!({ data: { finishing: true } }));
    // finish() and result() take their time past the cap and its grace
    vi.advanceTimersByTime(5000);
    expect(stopped).toBe(0);
    const early = { early: true, fraction: 0.2 };
    act(() => workers[0].onmessage!({ data: { positions: new Float32Array(6).fill(7), done: true, converged: false, stopped: early } }));
    expect(stopped).toBe(1);
    expect(graph.getNodeAttribute("n0", "x")).toBe(7);
    expect(run.stopped?.()).toEqual(early);
    // Timed from the call to when the view says it drew them
    const ran = run.ran!(before + 1000)!;
    expect(ran).toMatchObject({ preset: "classic", device: "cpu", cut: true });
    expect(ran.ms).toBeGreaterThan(900);
    expect(ran.ms).toBeLessThanOrEqual(1000);
  });
});

describe("kosmeo on the main thread", () => {
  it("lays the graph out where the page has no workers, and loads no worker", async () => {
    vi.stubGlobal("Worker", undefined);
    const graph = chain(3);
    let stopped = 0;
    startEngineLayout(graph, "classic", () => void stopped++);
    await settle();
    expect(workers).toHaveLength(0);
    expect(here.runs).toHaveLength(1);
    expect(here.runs[0].nodeCount).toBe(3);
    expect(here.runs[0].options.preset).toBe("classic");
    expect(graph.mapNodes((_id, attrs) => [attrs.x, attrs.y])).toEqual([
      [1, 2],
      [1, 2],
      [1, 2],
    ]);
    expect(stopped).toBe(1);
  });

  it("takes a kosmeo recipe's options as they are", async () => {
    vi.stubGlobal("Worker", undefined);
    // As kosmeo's recipes/ gives them: `options` beside its `preset`
    const recipe = { preset: "tree", options: { dials: { cross: 0.199, cross_angle: 0.3495, centre: 0 }, treeStyle: "compact" } };
    startEngineLayout(chain(3), recipe.preset as never, () => {}, undefined, {}, undefined, null, null, null, recipe.options as never);
    await settle();
    expect(here.runs).toHaveLength(1);
    expect(here.runs[0].options.preset).toBe("tree");
    expect(here.runs[0].options.dials).toEqual(recipe.options.dials);
    expect(here.runs[0].options.treeStyle).toBe("compact");
  });

  it("takes the request over from a worker the page refused, and later runs start no worker", async () => {
    // A fresh module: the refusal sticks for the page
    vi.resetModules();
    const fresh = await import("../../src/graph/layout.js");
    // A refused worker errors before it could say ready
    answers.held = true;
    const graph = chain(3);
    let stopped = 0;
    fresh.startEngineLayout(graph, "stress", () => void stopped++);
    await settle();
    const worker = live()[0];
    expect(worker.sent).toHaveLength(1);
    act(() => worker.errors.forEach((e) => e()));
    await settle();
    expect(here.runs.map((r) => r.options.preset)).toEqual(["stress"]);
    expect(graph.mapNodes((_id, attrs) => [attrs.x, attrs.y])).toEqual([
      [1, 2],
      [1, 2],
      [1, 2],
    ]);
    expect(stopped).toBe(1);
    // No second refused worker (and its console error) for the next run or a view that holds the engine
    const spawned = workers.length;
    const release = fresh.holdEngine();
    fresh.startEngineLayout(chain(3), "classic", () => void stopped++);
    await settle();
    expect(workers).toHaveLength(spawned);
    expect(here.runs).toHaveLength(2);
    expect(stopped).toBe(2);
    release();
  });

  it("a stop ends kosmeo's run there: its newest frame stays, onStop once, no step after", async () => {
    vi.stubGlobal("Worker", undefined);
    here.hold = true;
    const graph = chain(3);
    let stopped = 0;
    const run = startEngineLayout(graph, "classic", () => void stopped++);
    await settle();
    expect(run.isRunning()).toBe(true);
    run.stop();
    run.stop();
    const steps = here.steps;
    await slice();
    expect(here.steps).toBe(steps);
    expect(graph.mapNodes((_id, attrs) => [attrs.x, attrs.y])).toEqual([
      [3, 4],
      [3, 4],
      [3, 4],
    ]);
    expect(stopped).toBe(1);
    expect(run.isRunning()).toBe(false);
  });

  /** Runs a held layout on this thread for `slices` slices; each step() call's batch, 0 for a pause. */
  async function sliced(preset: "multilevel" | "stress", slices: number) {
    vi.stubGlobal("Worker", undefined);
    vi.spyOn(performance, "now").mockImplementation(() => here.clock);
    here.hold = true;
    const run = startEngineLayout(chain(3), preset, () => {});
    await settle();
    for (let i = 0; i < slices; i++) await slice();
    run.stop();
    return here.batches;
  }

  /** Each slice's cost, as the clock moved between two pauses. */
  const sliceCosts = (calls: number[], cost: (call: number) => number) => {
    const costs = [0];
    let call = 0;
    for (const batch of calls) {
      if (batch === 0) costs.push(0);
      else costs[costs.length - 1] += batch * cost(++call);
    }
    return costs;
  };

  it("a force run steps one iteration per call, so a cheap coarse level never sizes a call on the costly fine one", async () => {
    // A multilevel run: steps of a coarse level cost microseconds, the finest level's milliseconds
    here.cost = (call) => (call <= 20_000 ? 0.001 : 5);
    const calls = await sliced("multilevel", 8);
    expect(calls.filter((b) => b > 0).length).toBeGreaterThan(20_000);
    expect(calls.every((b) => b <= 1)).toBe(true);
    // A slice ends once it has used MAIN_SLICE_MS: at most one fine step past it
    for (const cost of sliceCosts(calls, here.cost)) expect(cost).toBeLessThanOrEqual(MAIN_SLICE_MS + 5);
  });

  it("an energy run's chunk at most doubles up to 16 moves, and is one move again after a chunk that ran over the slice", async () => {
    here.engine = "energy";
    // Cheap moves, then one that costs 10 ms (kosmeo near 1,000 nodes), then cheap again
    here.cost = (call) => (call === 8 ? 10 : 0.01);
    const calls = (await sliced("stress", 6)).filter((b) => b > 0);
    expect(Math.max(...calls)).toBe(16);
    calls.forEach((batch, i) => {
      if (i > 0) expect(batch, `call ${i + 1} after ${calls[i - 1]}`).toBeLessThanOrEqual(2 * calls[i - 1]);
    });
    expect(calls[8], "the call after the costly chunk").toBe(1);
  });

  it("at the cap, the run there hands back its result(), as the worker does, onStop once", async () => {
    vi.stubGlobal("Worker", undefined);
    here.hold = true;
    const graph = chain(3);
    let stopped = 0;
    const run = startEngineLayout(graph, "classic", () => void stopped++, 100);
    await settle();
    expect(stopped).toBe(0);
    vi.advanceTimersByTime(100);
    await slice();
    // finished early, then result()'s positions (fitted, pushed apart), not the last step's
    expect(here.finished).toBe(1);
    expect(graph.mapNodes((_id, attrs) => [attrs.x, attrs.y])).toEqual([
      [1, 2],
      [1, 2],
      [1, 2],
    ]);
    expect(stopped).toBe(1);
    expect(run.isRunning()).toBe(false);
  });

  it("at the cap with hide, kosmeo's layers come back too", async () => {
    vi.stubGlobal("Worker", undefined);
    here.hold = true;
    here.hidden = { kind: "node", type: "City", nodes: 1, edges: 0 };
    const graph = new MultiDirectedGraph();
    graph.addNode("a", { x: 0, y: 0, size: 5, category: "Person" });
    graph.addNode("b", { x: 1, y: 0, size: 5, category: "City" });
    graph.addEdge("a", "b", { relType: "LIVES_IN" });
    const got: unknown[] = [];
    startEngineLayout(graph, "classic", () => {}, 100, {}, undefined, null, null, { hide: { node: "City" }, onLayers: (d) => got.push(d) });
    await settle();
    vi.advanceTimersByTime(100);
    await slice();
    expect(got).toHaveLength(1);
    expect(got[0]).toMatchObject({ hidden: here.hidden });
  });

  it("detached, the run there writes nothing until it stops, then its positions in one update", async () => {
    vi.stubGlobal("Worker", undefined);
    here.hold = true;
    const graph = chain(3);
    let stopped = 0;
    startEngineLayout(graph, "classic", () => void stopped++, 100, { detached: true });
    await settle();
    await slice();
    expect(graph.mapNodes((_id, attrs) => [attrs.x, attrs.y])).toEqual([
      [0, 0],
      [1, 0],
      [2, 0],
    ]);
    vi.advanceTimersByTime(100);
    await slice();
    expect(graph.mapNodes((_id, attrs) => [attrs.x, attrs.y])).toEqual([
      [1, 2],
      [1, 2],
      [1, 2],
    ]);
    expect(stopped).toBe(1);
  });
});
