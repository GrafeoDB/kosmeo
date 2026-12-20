import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { MultiDirectedGraph } from "graphology";
import type { Attributes } from "graphology-types";
import type { LayerData } from "../../src/graph/layers.js";
import { VIEW_NOTES } from "../../src/graph/texts.js";
import { ViewCoverContext } from "../../src/page/host.js";
import { StrictMode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CategoryProvider, GraphView, locationOf, ThemeProvider, type GraphData, type GraphViewProps } from "../../src/index.js";
import { citiesGraph, peopleInCities } from "../fixtures/cities.js";

// GraphView with a stand-in renderer (jsdom has no WebGL); the graph comes out through onReady. Each graph the
// renderer shows (each swap) starts a camera, which records every move (a fit or a view taken over), a framing (a
// bounding box that differs per graph) and the frame callback bound for it, newest last
type Camera = { x: number; y: number; ratio: number; angle: number };
type BBox = { x: [number, number]; y: [number, number] };
type Fake = { camera: Camera; moves: Partial<Camera>[]; bbox: BBox; custom: BBox | null; frame: () => void; xs: number[] };
const renderers = vi.hoisted(() => [] as Fake[]);
// While set, an animation records where it goes and leaves the camera mid-way, as a running ease does
// Refreshes of the renderer: a layout whose positions arrive in one write needs one before its fit. `count`: full ones
// (every node and edge indexed again); `nodesOnly`: drawing what Sigma has pending after a positions-only write
const refreshes = vi.hoisted(() => ({ count: 0, nodesOnly: 0 }));
const eases = vi.hoisted(() => ({ hold: false, targets: [] as Partial<{ x: number; y: number; ratio: number; angle: number }>[] }));
// While set, a graph just swapped in is framed as Sigma frames it before its first frame (its normalization still a
// fresh one's, the graph 0 to 1 across the stage, so 700 times too large here) until drawSwapped draws it
const stale = vi.hoisted(() => ({ on: false, undrawn: false }));
vi.mock("../../src/graph/renderer.js", () => ({
  createRenderer: () => {
    const own = () => renderers[renderers.length - 1];
    const move = (state: Partial<Camera>) => {
      own().moves.push(state);
      Object.assign(own().camera, state);
    };
    const camera = {
      on: () => {},
      removeListener: () => {},
      getState: () => ({ ...own().camera }),
      isAnimating: () => false,
      setState: move,
      animate: (state: Partial<Camera>) => {
        if (!eases.hold) return Promise.resolve(move(state));
        // Still under way: it settles only when a later animation or a swap ends it, which this stand-in leaves out
        eases.targets.push(state);
        return new Promise<void>(() => {});
      },
    };
    const sigma = {
      getBBox: () => own().bbox,
      getCustomBBox: () => own().custom,
      setCustomBBox: (bbox: BBox | null) => void (own().custom = bbox),
      on: (event: string, fn: () => void) => void (event === "afterRender" && (own().frame = fn)),
      removeListener: () => {},
      kill: () => {},
      resize: () => {},
      getDimensions: () => ({ width: 0, height: 0 }),
      refresh: (opts?: unknown) => void (opts === undefined ? refreshes.count++ : refreshes.nodesOnly++),
      getSetting: () => false,
      setSetting: () => {},
      getCamera: () => camera,
      getNodeDisplayData: () => ({ x: 0.5, y: 0.5, size: 4 }),
      getNodeState: () => ({}),
      framedGraphToViewport: (p: { x: number; y: number }) => p,
      viewportToFramedGraph: (p: { x: number; y: number }) => p,
      // A 620 by 400 viewBox as Sigma frames it on an 800 by 600 stage: 90 to 710 across, 100 to 500 down
      graphToViewport: (p: { x: number; y: number }) => (stale.undrawn ? { x: 90 + p.x * 700, y: 100 - p.y * 700 } : { x: p.x + 90, y: 100 - p.y }),
    };
    // Each swap records the x positions the graph had when the renderer took it in
    const swap = (graph?: MultiDirectedGraph) =>
      void (
        (stale.undrawn = stale.on),
        renderers.push({
          camera: { x: 0.5, y: 0.5, ratio: 1, angle: 0 },
          moves: [],
          bbox: { x: [0, renderers.length + 1], y: [0, 1] },
          custom: null,
          frame: () => {},
          xs: graph ? graph.mapNodes((_id, a) => a.x as number) : [],
        })
      );
    return {
      sigma,
      swap,
      lost: () => false,
      select: () => {},
      placeLabels: () => {},
      relabel: () => {},
      frame: () => {},
      natural: () => {},
      captionWidth: () => 0,
      drawSwapped: () => void (stale.undrawn = false),
      reink: () => {},
    };
  },
}));

// jsdom has no Worker: a worker run moves nothing and stops when the test says so
const runs = vi.hoisted(() => [] as { stop(): void }[]);
// Each kosmeo run: its preset and warm start, as GraphView asked for them
const engineRuns = vi.hoisted(
  () =>
    [] as {
      preset: string;
      frame: [number, number] | null;
      warm: import("../../src/graph/layout.js").EngineWarm | null;
      layers: { hide: unknown } | null;
      options: unknown;
      quiet: boolean;
      reveals: number;
      onFallback?: (fallback: import("../../src/graph/layout.js").LayoutFallback) => void;
    }[],
);
// While set, a kosmeo run is done in the microtask after it starts, as a worker that answers before the renderer
const engineEarly = vi.hoisted(() => ({ on: false }));
vi.mock("../../src/graph/layout.js", async (original) => {
  const real = await original<typeof import("../../src/graph/layout.js")>();
  return {
    ...real,
    startEngineLayout: (graph: MultiDirectedGraph, preset: string, onStop: () => void, ...rest: unknown[]) => {
      const entry = {
        preset,
        frame: (rest[3] ?? null) as [number, number] | null,
        warm: (rest[4] ?? null) as (typeof engineRuns)[number]["warm"],
        layers: (rest[5] ?? null) as (typeof engineRuns)[number]["layers"],
        options: rest[6] ?? null,
        quiet: (rest[1] as { quiet?: boolean } | undefined)?.quiet === true,
        reveals: 0,
        onFallback: (rest[1] as { onFallback?: (typeof engineRuns)[number]["onFallback"] } | undefined)?.onFallback,
      };
      engineRuns.push(entry);
      let running = true;
      const run = {
        stop() {
          if (!running) return;
          running = false;
          // kosmeo's final positions, in one write
          graph.updateEachNodeAttributes((_id, attr) => ({ ...attr, x: Math.fround(attr.x + 0.5) }));
          onStop();
        },
      };
      runs.push(run);
      if (engineEarly.on) queueMicrotask(() => run.stop());
      return { isRunning: () => running, stop: () => run.stop(), reveal: () => void entry.reveals++ };
    },
  };
});

let graph: MultiDirectedGraph | null = null;
beforeEach(() => {
  renderers.length = 0;
  eases.hold = false;
  eases.targets = [];
  runs.length = 0;
  engineRuns.length = 0;
  engineEarly.on = false;
  graph = null;
});
afterEach(cleanup);

const person = (id: string, extra = {}) => ({ id, labels: ["Person"], properties: { name: id }, ...extra });
const knows = (source: string, target: string) => ({ id: `${source}-${target}`, type: "KNOWS", source, target, properties: {} });

const base: GraphData = {
  nodes: ["richard", "gavin", "jared", "monica", "erlich"].map((id) => person(id)),
  edges: [knows("richard", "gavin"), knows("richard", "jared"), knows("jared", "monica"), knows("erlich", "richard")],
};

/** The base result with new neighbours of `around`. */
function expanded(around: string, ids: string[], extra: Record<string, object> = {}): GraphData {
  return {
    ...base,
    nodes: [...base.nodes, ...ids.map((id) => person(id, extra[id]))],
    edges: [...base.edges, ...ids.map((id) => knows(around, id))],
  };
}

function ui(props: Partial<GraphViewProps>, strict = false) {
  const view = (
    <ThemeProvider>
      <CategoryProvider>
        <GraphView nodes={base.nodes} edges={base.edges} layout="circular" onReady={(api) => void (graph = api?.graph ?? null)} {...props} />
      </CategoryProvider>
    </ThemeProvider>
  );
  return strict ? <StrictMode>{view}</StrictMode> : view;
}

const done = () => waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
const positions = () => new Map(graph!.mapNodes((id, { x, y }) => [id, { x, y }] as const));
const distance = (a: Attributes, b: Attributes) => Math.hypot(a.x - b.x, a.y - b.y);

/** The positions of the first graph, then the view given `next` (props) once it is done again. */
async function update(first: Partial<GraphViewProps>, next: Partial<GraphViewProps>, strict = false) {
  const view = render(ui(first, strict));
  await done();
  const before = positions();
  const old = graph;
  view.rerender(ui(next, strict));
  await waitFor(() => expect(graph).not.toBe(old));
  await done();
  return { view, before };
}

describe("GraphView with a kosmeo layout", () => {
  /** The view laid out with `layout`, its first run stopped, then given `next`; the last kosmeo run asked for. */
  async function engineUpdate(next: Partial<GraphViewProps>, first: Partial<GraphViewProps> = {}) {
    const view = render(ui({ layout: "multilevel", ...first }));
    await waitFor(() => expect(runs).toHaveLength(1));
    act(() => runs[0].stop());
    await done();
    const before = positions();
    view.rerender(ui({ layout: "multilevel", ...first, ...next }));
    await waitFor(() => expect(runs).toHaveLength(2));
    act(() => runs[1].stop());
    await done();
    return { before, run: engineRuns[engineRuns.length - 1] };
  }

  it("lays the graph out for the whole padded stage: the frame is the same with a small legend and a tall one", async () => {
    // An 800 by 600 stage with the legend at its bottom left, first short, then nearly the stage's height
    let legend = DOMRect.fromRect({ x: 12, y: 540, width: 160, height: 48 });
    const rect = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      if (this.classList.contains("gu-graph-stage")) return DOMRect.fromRect({ x: 0, y: 0, width: 800, height: 600 });
      if (this.classList.contains("gu-legend")) return legend;
      return DOMRect.fromRect({ x: 0, y: 0, width: 0, height: 0 });
    });
    const stage = (el: Element) => el.classList.contains("gu-graph-stage");
    Object.defineProperty(HTMLElement.prototype, "clientWidth", {
      configurable: true,
      get() {
        return stage(this) ? 800 : 0;
      },
    });
    Object.defineProperty(HTMLElement.prototype, "clientHeight", {
      configurable: true,
      get() {
        return stage(this) ? 600 : 0;
      },
    });
    try {
      const first = render(ui({ layout: "multilevel" }));
      await waitFor(() => expect(engineRuns).toHaveLength(1));
      first.unmount();
      legend = DOMRect.fromRect({ x: 12, y: 100, width: 160, height: 488 });
      render(ui({ layout: "multilevel" }));
      await waitFor(() => expect(engineRuns).toHaveLength(2));
      expect(engineRuns[0].frame).not.toBeNull();
      expect(engineRuns[1].frame).toEqual(engineRuns[0].frame);
      // The stage inside the padding: as wide as the stage less its sides, as tall as the stage
      expect(engineRuns[0].frame![0]).toBeGreaterThan(700);
    } finally {
      rect.mockRestore();
      delete (HTMLElement.prototype as { clientWidth?: number }).clientWidth;
      delete (HTMLElement.prototype as { clientHeight?: number }).clientHeight;
    }
  });

  it("waits for a sized stage: a stage without a size yet starts no run until it has one, then the run has its frame", async () => {
    // A production page: the stage's styles arrive after the view starts, so it has no height at first
    const size = { width: 0, height: 0 };
    const observers: (() => void)[] = [];
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(report: () => void) {
          observers.push(report);
        }
        observe() {}
        disconnect() {}
      },
    );
    const stage = (el: Element) => el.classList.contains("gu-graph-stage");
    Object.defineProperty(HTMLElement.prototype, "clientWidth", {
      configurable: true,
      get() {
        return stage(this) ? size.width : 0;
      },
    });
    Object.defineProperty(HTMLElement.prototype, "clientHeight", {
      configurable: true,
      get() {
        return stage(this) ? size.height : 0;
      },
    });
    try {
      render(ui({ layout: "multilevel" }));
      await waitFor(() => expect(renderers.length).toBeGreaterThan(0));
      await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "running"));
      act(() => observers.forEach((report) => report()));
      expect(engineRuns).toHaveLength(0);
      size.width = 800;
      size.height = 600;
      act(() => observers.forEach((report) => report()));
      await waitFor(() => expect(engineRuns).toHaveLength(1));
      expect(engineRuns[0].frame).not.toBeNull();
      expect(engineRuns[0].frame![0]).toBeGreaterThan(0);
      expect(engineRuns[0].frame![1]).toBeGreaterThan(0);
    } finally {
      delete (HTMLElement.prototype as { clientWidth?: number }).clientWidth;
      delete (HTMLElement.prototype as { clientHeight?: number }).clientHeight;
      vi.unstubAllGlobals();
    }
  });

  it("notes a shown stage its container gives no height, warns once, and clears both at the first size; a hidden one stays silent", async () => {
    const size = { width: 800, height: 0 };
    let shown = true;
    const observers: (() => void)[] = [];
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(report: () => void) {
          observers.push(report);
        }
        observe() {}
        disconnect() {}
      },
    );
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    // jsdom lays nothing out: the stage's size and whether it is shown come from the test
    Object.defineProperty(HTMLElement.prototype, "checkVisibility", { configurable: true, value: () => shown });
    const stage = (el: Element) => el.classList.contains("gu-graph-stage");
    Object.defineProperty(HTMLElement.prototype, "clientWidth", {
      configurable: true,
      get() {
        return stage(this) ? size.width : 0;
      },
    });
    Object.defineProperty(HTMLElement.prototype, "clientHeight", {
      configurable: true,
      get() {
        return stage(this) ? size.height : 0;
      },
    });
    try {
      const flat = render(ui({ layout: "multilevel" }));
      await waitFor(() => expect(screen.getByText(VIEW_NOTES.noSize)).toBeInTheDocument());
      expect(document.querySelector(".gu-graph")).toHaveAttribute("data-flat", "true");
      expect(warn).toHaveBeenCalledTimes(1);
      expect(engineRuns).toHaveLength(0);
      size.height = 600;
      act(() => observers.forEach((report) => report()));
      await waitFor(() => expect(engineRuns).toHaveLength(1));
      expect(screen.queryByText(VIEW_NOTES.noSize)).toBeNull();
      expect(document.querySelector(".gu-graph")).not.toHaveAttribute("data-flat");
      flat.unmount();

      // A collapsed tab: not shown, so no note and no warning
      shown = false;
      size.height = 0;
      render(ui({ layout: "multilevel" }));
      await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "running"));
      expect(screen.queryByText(VIEW_NOTES.noSize)).toBeNull();
      expect(warn).toHaveBeenCalledTimes(1);
    } finally {
      delete (HTMLElement.prototype as { checkVisibility?: unknown }).checkVisibility;
      delete (HTMLElement.prototype as { clientWidth?: number }).clientWidth;
      delete (HTMLElement.prototype as { clientHeight?: number }).clientHeight;
      warn.mockRestore();
      vi.unstubAllGlobals();
    }
  });

  /** Runs `test` with the stage at 800 by 600 from the start, as a page whose styles are in. */
  async function sized(test: () => Promise<void>) {
    const stage = (el: Element) => el.classList.contains("gu-graph-stage");
    Object.defineProperty(HTMLElement.prototype, "clientWidth", {
      configurable: true,
      get() {
        return stage(this) ? 800 : 0;
      },
    });
    Object.defineProperty(HTMLElement.prototype, "clientHeight", {
      configurable: true,
      get() {
        return stage(this) ? 600 : 0;
      },
    });
    try {
      await test();
    } finally {
      delete (HTMLElement.prototype as { clientWidth?: number }).clientWidth;
      delete (HTMLElement.prototype as { clientHeight?: number }).clientHeight;
    }
  }

  it("starts kosmeo before the renderer takes the graph; done first, the renderer takes the final positions in, once", async () => {
    await sized(async () => {
      engineEarly.on = true;
      const before = refreshes.count;
      render(ui({ layout: "multilevel" }));
      await waitFor(() => expect(document.querySelector(".gu-graph")).toHaveAttribute("data-layout", "done"));
      expect(engineRuns).toHaveLength(1);
      expect(engineRuns[0].quiet).toBe(true);
      expect(engineRuns[0].reveals).toBe(0);
      expect(engineRuns[0].frame).toEqual([800 - 60, 600 - 60]);
      // The swap had the final positions: no second full refresh
      expect(renderers[renderers.length - 1].xs).toEqual(graph!.mapNodes((_id, a) => a.x));
      expect(refreshes.count).toBe(before);
    });
  });

  it("kosmeo started before the renderer, still running when it takes the graph: its progress shows, and a draw at the end", async () => {
    await sized(async () => {
      render(ui({ layout: "multilevel" }));
      await waitFor(() => expect(renderers.length).toBeGreaterThan(0));
      await waitFor(() => expect(engineRuns[0]?.reveals).toBe(1));
      expect(engineRuns).toHaveLength(1);
      expect(engineRuns[0].quiet).toBe(true);
      const before = { ...refreshes };
      act(() => runs[0].stop());
      await done();
      expect(refreshes).toEqual({ count: before.count, nodesOnly: before.nodesOnly + 1 });
    });
  });

  it("draws the renderer before it is done, so the fit reads the final positions: only x and y moved, so nothing is indexed again", async () => {
    render(ui({ layout: "multilevel" }));
    await waitFor(() => expect(runs).toHaveLength(1));
    const before = { ...refreshes };
    act(() => runs[0].stop());
    await done();
    expect(refreshes).toEqual({ count: before.count, nodesOnly: before.nodesOnly + 1 });
  });

  it("hide is not sent to a preset that refuses it: tree lays out without layers", async () => {
    render(ui({ layout: "tree", hide: "auto" }));
    await waitFor(() => expect(engineRuns).toHaveLength(1));
    expect(engineRuns[0].layers).toBeNull();
  });

  it("a kosmeo run with hide refreshes the renderer in full when it is done: its result can change the layers too", async () => {
    render(ui({ layout: "multilevel", hide: "auto" }));
    await waitFor(() => expect(runs).toHaveLength(1));
    const before = { ...refreshes };
    act(() => runs[0].stop());
    await done();
    expect(refreshes.count).toBe(before.count + 1);
    expect(refreshes.nodesOnly).toBe(before.nodesOnly);
  });

  it("a new hidden type is a warm start from where every node is, with the view's preset and kosmeo's hide move cap", async () => {
    const view = render(ui({ layout: "multilevel" }));
    await waitFor(() => expect(runs).toHaveLength(1));
    act(() => runs[0].stop());
    await done();
    const before = positions();
    const first = graph;
    view.rerender(ui({ layout: "multilevel", hide: { node: "City" } }));
    await waitFor(() => expect(runs).toHaveLength(2));
    const run = engineRuns[1];
    expect(graph).toBe(first);
    expect(run.preset).toBe("multilevel");
    expect(run.layers!.hide).toEqual({ node: "City" });
    expect(run.warm!.hideMove).toBe(true);
    expect(run.warm!.anchor).toBeNull();
    expect(run.warm!.pinned.size).toBe(0);
    expect(new Map(run.warm!.previous)).toEqual(before);
  });

  it("an expansion with hide auto keeps the types the last run hid, so growing the graph never flips the layers", async () => {
    for (const [hiddenTypes, asked] of [
      [
        [
          { kind: "edge", type: "KNOWS", score: 1, hiddenNodes: 0 },
          { kind: "node", type: "City", score: 0.5, hiddenNodes: 1 },
        ],
        { node: "City", edge: "KNOWS" },
      ],
      [[], undefined],
    ] as const) {
      runs.length = 0;
      engineRuns.length = 0;
      const view = render(ui({ layout: "multilevel", hide: "auto" }));
      await waitFor(() => expect(runs).toHaveLength(1));
      const n = graph!.order;
      const { onLayers } = engineRuns[0].layers as unknown as { onLayers(data: LayerData): void };
      const data: LayerData = {
        layer: new Int8Array(n),
        opacity: new Float32Array(n).fill(1),
        derived: new Uint32Array(),
        hidden: null,
        hiddenTypes: [...hiddenTypes],
      };
      act(() => onLayers(data));
      act(() => runs[0].stop());
      await done();
      view.rerender(ui({ layout: "multilevel", hide: "auto", ...expanded("monica", ["laurie"]), anchorId: "monica" }));
      await waitFor(() => expect(runs).toHaveLength(2));
      // Kept as kosmeo chose them; with none hidden, the expansion runs on one layer
      expect(engineRuns[1].layers?.hide).toEqual(asked);
      view.unmount();
    }
  });

  it("hide off lays nothing out again: the layers come off, the nodes stay", async () => {
    const view = render(ui({ layout: "multilevel", hide: "auto" }));
    await waitFor(() => expect(runs).toHaveLength(1));
    act(() => runs[0].stop());
    await done();
    const before = positions();
    view.rerender(ui({ layout: "multilevel", hide: null }));
    await done();
    expect(runs).toHaveLength(1);
    expect(positions()).toEqual(before);
  });

  it("hands the app's kosmeo options to the layout", async () => {
    render(ui({ layout: "multilevel", layoutOptions: { seed: 3 } }));
    await waitFor(() => expect(engineRuns).toHaveLength(1));
    expect(engineRuns[0].options).toEqual({ seed: 3 });
  });

  it("lays a fresh result out with the preset asked for, from scratch", async () => {
    render(ui({ layout: "multilevel" }));
    await waitFor(() => expect(engineRuns).toHaveLength(1));
    expect(engineRuns[0]).toMatchObject({ preset: "multilevel", warm: null });
  });

  it("an expansion keeps the shown nodes exactly (place new), with the new ones around the anchor", async () => {
    const { before, run } = await engineUpdate({ ...expanded("monica", ["laurie", "ron"]), anchorId: "monica" });
    expect(run.warm!.anchor).toBe("monica");
    expect(run.warm!.placeNew).toBe(true);
    expect([...run.warm!.previous.keys()].sort()).toEqual([...before.keys()].sort());
    // place "new" keeps them still: a pin is only the user's
    expect(run.warm!.pinned.size).toBe(0);
    expect(run.warm!.previous.has("laurie")).toBe(false);
    for (const [id, at] of before) expect(positions().get(id)).toEqual(at);
  });

  it("a warm edit is a warm layout from where the nodes were, nothing pinned, no anchor", async () => {
    const { before, run } = await engineUpdate({ ...expanded("monica", ["laurie"]), relayout: "warm" });
    expect(run.warm!.anchor).toBeNull();
    expect(run.warm!.placeNew).toBe(false);
    expect(run.warm!.pinned.size).toBe(0);
    expect([...run.warm!.previous.keys()].sort()).toEqual([...before.keys()].sort());
    // The kept nodes are not held: kosmeo may move them a little
    expect(graph!.getNodeAttribute("richard", "fixed")).toBeFalsy();
  });

  it("an edit with relayout none shows without a layout, also with kosmeo", async () => {
    const view = render(ui({ layout: "multilevel" }));
    await waitFor(() => expect(runs).toHaveLength(1));
    act(() => runs[0].stop());
    await done();
    const before = positions();
    view.rerender(ui({ layout: "multilevel", ...expanded("monica", ["laurie"]), relayout: "none" }));
    await waitFor(() => expect(graph!.hasNode("laurie")).toBe(true));
    await done();
    expect(engineRuns).toHaveLength(1);
    expect(runs).toHaveLength(1);
    for (const [id, at] of before) expect(positions().get(id)).toEqual(at);
  });

  it("a warm edit under a layout of this thread is an edit without a layout, as none", async () => {
    const { before } = await update({}, { ...expanded("monica", ["laurie"]), relayout: "warm" });
    expect(engineRuns).toHaveLength(0);
    for (const [id, at] of before) expect(positions().get(id)).toEqual(at);
  });

  it("pins are pinned where they were, in a layout of a new result", async () => {
    const first = { pinnedIds: ["richard"] };
    const { before, run } = await engineUpdate({ nodes: [...base.nodes], edges: base.edges }, first);
    expect([...run.warm!.pinned]).toEqual(["richard"]);
    expect(run.warm!.previous.get("richard")).toEqual(before.get("richard"));
    expect(run.warm!.anchor).toBeNull();
  });

  it("an expansion under any other layout is kosmeo's classic, placing only the new nodes", async () => {
    for (const layout of ["circular", "random"] as const) {
      engineRuns.length = 0;
      const view = render(ui({ layout }));
      await done();
      engineEarly.on = true;
      view.rerender(ui({ layout, ...expanded("monica", ["laurie"]), anchorId: "monica" }));
      await waitFor(() => expect(engineRuns).toHaveLength(1));
      await done();
      engineEarly.on = false;
      expect(engineRuns[0].preset).toBe("classic");
      expect(engineRuns[0].warm).toMatchObject({ anchor: "monica", placeNew: true });
      view.unmount();
    }
  });
});

describe("a layout kosmeo refuses", () => {
  it("is said to the app, with kosmeo's code and detail and what ran instead, and on the stage", async () => {
    const said: unknown[] = [];
    render(ui({ layout: "stress", onLayoutFallback: (f) => void said.push(f) }));
    await waitFor(() => expect(engineRuns).toHaveLength(1));
    const refusal = { preset: "stress", error: "stress takes at most 5,000 nodes.", code: "TooLarge", detail: { limit: 5000 } };
    act(() => engineRuns[0].onFallback!({ ...refusal, ran: "classic" }));
    expect(said).toEqual([{ ...refusal, ran: "classic" }]);
    // In the stage's note, a polite live region
    expect(document.querySelector('.gu-graph-note[role="status"]')!.textContent).toBe(VIEW_NOTES.layoutFallback("stress", refusal.error, "classic"));
    act(() => engineRuns[0].onFallback!({ ...refusal, ran: "circular" }));
    expect(said).toHaveLength(2);
    expect(document.querySelector(".gu-graph-note")!.textContent).toBe("Shown on a circle instead of stress: stress takes at most 5,000 nodes.");
  });

  it("leaves the app's own note in place, and goes with the graph it was for", async () => {
    const view = render(ui({ layout: "stress", note: "Pick a node to connect." }));
    await waitFor(() => expect(engineRuns).toHaveLength(1));
    act(() => engineRuns[0].onFallback!({ preset: "stress", error: "no", ran: "classic" }));
    const floats = () => [...document.querySelectorAll(".gu-graph-note > .gu-float")].map((p) => p.textContent);
    expect(floats()).toEqual(["Pick a node to connect.", VIEW_NOTES.layoutFallback("stress", "no", "classic")]);
    view.rerender(ui({ layout: "stress", note: "Pick a node to connect.", ...expanded("monica", ["laurie"]) }));
    await waitFor(() => expect(floats()).toEqual(["Pick a node to connect."]));
  });
});

describe("GraphView layouts", () => {
  it("lays a circular layout out on one circle, without a layout run", async () => {
    render(ui({ layout: "circular" }));
    await done();
    expect(engineRuns).toHaveLength(0);
    const points = [...positions().values()];
    const radius = distance(points[0], { x: 0, y: 0 });
    for (const p of points) expect(distance(p, { x: 0, y: 0 })).toBeCloseTo(radius, 6);
  });

  it("lays the same graph out again when the layout changes, pinned nodes staying put", async () => {
    const view = render(ui({ pinnedIds: ["gavin"] }));
    await done();
    const gavin = graph!.getNodeAttributes("gavin");
    let before = positions();
    const first = graph;
    for (const layout of ["random", "circular"] as const) {
      view.rerender(ui({ pinnedIds: ["gavin"], layout }));
      await done();
      expect(graph).toBe(first);
      expect(positions().get("gavin")).toEqual({ x: gavin.x, y: gavin.y });
      expect(positions().get("richard")).not.toEqual(before.get("richard"));
      before = positions();
    }
  });

  it("random is the same layout every time", async () => {
    const view = render(ui({ layout: "random" }));
    await done();
    const first = positions();
    view.unmount();
    render(ui({ layout: "random" }));
    await done();
    expect(positions()).toEqual(first);
  });
});

describe("GraphView given positions", () => {
  const placed: GraphData = {
    ...base,
    nodes: base.nodes.map((n, i) => ({ ...n, position: { x: 100 + 40 * i, y: 50 + 30 * i } })),
  };

  it('layout "given" puts every node at its position and runs no layout', async () => {
    render(ui({ ...placed, layout: "given" }));
    await done();
    expect(engineRuns).toHaveLength(0);
    expect(positions().get("gavin")).toEqual({ x: 140, y: 80 });
  });

  it("in a box, an unpositioned node keeps its spot when the given layout runs again", async () => {
    const partly: GraphData = { ...placed, nodes: placed.nodes.map((n) => (n.id === "erlich" ? { ...n, position: undefined } : n)) };
    const view = render(ui({ ...partly, layout: "given", viewBox: { width: 620, height: 400 } }));
    await done();
    const first = positions().get("erlich");
    view.rerender(ui({ ...partly, layout: "circular", viewBox: { width: 620, height: 400 } }));
    await done();
    view.rerender(ui({ ...partly, layout: "given", viewBox: { width: 620, height: 400 } }));
    await done();
    expect(positions().get("erlich")).toEqual(first);
  });

  it("an expansion under given positions in a box stays framed on the box, and Fit returns to it", async () => {
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(800);
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
    try {
      const view = render(ui({ ...placed, layout: "given", viewBox: { width: 620, height: 400 } }));
      await done();
      engineEarly.on = true;
      view.rerender(ui({ ...expanded("monica", ["laurie"]), anchorId: "monica", layout: "given", viewBox: { width: 620, height: 400 } }));
      await waitFor(() => expect(renderers).toHaveLength(2));
      await done();
      await new Promise((r) => setTimeout(r, 20));
      expect(renderers[1].custom).toEqual({ x: [0, 620], y: [-400, 0] });
      expect(renderers[1].moves).toEqual([]);
      fireEvent.click(screen.getByRole("button", { name: "Fit to view" }));
      await waitFor(() => expect(renderers[1].moves.at(-1)).toEqual({ x: 0.5, y: 0.5, ratio: 1, angle: 0 }));
    } finally {
      vi.restoreAllMocks();
    }
  });

  it("in a box, a node without a position starts at the box's middle, not its corner", async () => {
    const partly: GraphData = { ...placed, nodes: placed.nodes.map((n) => (n.id === "erlich" ? { ...n, position: undefined } : n)) };
    render(ui({ ...partly, layout: "given", viewBox: { width: 620, height: 400 } }));
    await done();
    const erlich = positions().get("erlich")!;
    expect(Math.hypot(erlich.x - 310, erlich.y + 200)).toBeLessThan(60);
  });

  it("with a viewBox the positions are the box's, y down as in SVG, and the camera frames the whole box", async () => {
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(800);
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
    try {
      render(ui({ ...placed, layout: "given", viewBox: { width: 620, height: 400 } }));
      await done();
      await waitFor(() => expect(renderers).toHaveLength(1));
      // Graph y grows up: the box's y is flipped
      expect(positions().get("gavin")).toEqual({ x: 140, y: -80 });
      expect(renderers[0].custom).toEqual({ x: [0, 620], y: [-400, 0] });
      // The camera stays on the box, not fitted to the nodes
      await new Promise((r) => setTimeout(r, 20));
      expect(renderers[0].moves).toEqual([]);
    } finally {
      vi.restoreAllMocks();
    }
  });

  it("with a viewBox the legend covers, the camera moves the whole box clear of it", async () => {
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(800);
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
    // The legend at the stage's bottom left, over the box's corner
    const legend = { left: 12, top: 440, right: 172, bottom: 588 };
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      // The stage fills the view; every other float is empty
      const none = { left: 0, top: 0, right: 0, bottom: 0 };
      const r = this.classList.contains("gu-legend") ? legend : this.classList.contains("gu-graph-stage") ? { left: 0, top: 0, right: 800, bottom: 600 } : none;
      return { ...r, x: r.left, y: r.top, width: r.right - r.left, height: r.bottom - r.top, toJSON: () => r } as DOMRect;
    });
    try {
      render(ui({ ...placed, layout: "given", viewBox: { width: 620, height: 400 } }));
      await done();
      await waitFor(() => expect(renderers).toHaveLength(1));
      expect(renderers[0].custom).toEqual({ x: [0, 620], y: [-400, 0] });
      await waitFor(() => expect(renderers[0].moves).toHaveLength(1));
      expect(renderers[0].moves[0]).not.toEqual({ x: 0.5, y: 0.5, ratio: 1, angle: 0 });
    } finally {
      vi.restoreAllMocks();
    }
  });

  it("with a viewBox the zoom buttons cover, the camera moves the whole box clear of them", async () => {
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(800);
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
    // The zoom buttons at the stage's bottom right, over the box's corner
    const zoom = { left: 690, top: 440, right: 726, bottom: 548 };
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      // The stage fills the view; every other float is empty
      const none = { left: 0, top: 0, right: 0, bottom: 0 };
      const r = this.classList.contains("gu-zoom") ? zoom : this.classList.contains("gu-graph-stage") ? { left: 0, top: 0, right: 800, bottom: 600 } : none;
      return { ...r, x: r.left, y: r.top, width: r.right - r.left, height: r.bottom - r.top, toJSON: () => r } as DOMRect;
    });
    try {
      render(ui({ ...placed, layout: "given", viewBox: { width: 620, height: 400 } }));
      await done();
      await waitFor(() => expect(renderers).toHaveLength(1));
      expect(renderers[0].custom).toEqual({ x: [0, 620], y: [-400, 0] });
      await waitFor(() => expect(renderers[0].moves).toHaveLength(1));
      expect(renderers[0].moves[0]).not.toEqual({ x: 0.5, y: 0.5, ratio: 1, angle: 0 });
    } finally {
      vi.restoreAllMocks();
    }
  });

  for (const toggleClass of ["gu-box-toggle", "gu-lasso-toggle"])
    it(`with a viewBox the ${toggleClass === "gu-box-toggle" ? "Box" : "Lasso"} select toggle covers, the camera moves the whole box clear of it`, async () => {
      vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(800);
      vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
      // The toggle above the zoom column, over the box's right edge
      const toggle = { left: 690, top: 400, right: 726, bottom: 436 };
      vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
        const none = { left: 0, top: 0, right: 0, bottom: 0 };
        const r = this.classList.contains(toggleClass)
          ? toggle
          : this.classList.contains("gu-graph-stage")
            ? { left: 0, top: 0, right: 800, bottom: 600 }
            : none;
        return { ...r, x: r.left, y: r.top, width: r.right - r.left, height: r.bottom - r.top, toJSON: () => r } as DOMRect;
      });
      try {
        render(ui({ ...placed, layout: "given", viewBox: { width: 620, height: 400 }, onSelectMany: () => {} }));
        await done();
        await waitFor(() => expect(renderers).toHaveLength(1));
        await waitFor(() => expect(renderers[0].moves).toHaveLength(1));
        expect(renderers[0].moves[0]).not.toEqual({ x: 0.5, y: 0.5, ratio: 1, angle: 0 });
      } finally {
        vi.restoreAllMocks();
      }
    });

  it("a viewBox fitted before Sigma's first frame for the graph is measured as it will draw, not by its old framing", async () => {
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(800);
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
    // The legend over the box's corner, so the fit measures the box
    const legend = { left: 12, top: 440, right: 172, bottom: 588 };
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      const none = { left: 0, top: 0, right: 0, bottom: 0 };
      const r = this.classList.contains("gu-legend") ? legend : this.classList.contains("gu-graph-stage") ? { left: 0, top: 0, right: 800, bottom: 600 } : none;
      return { ...r, x: r.left, y: r.top, width: r.right - r.left, height: r.bottom - r.top, toJSON: () => r } as DOMRect;
    });
    stale.on = true;
    try {
      render(ui({ ...placed, layout: "given", viewBox: { width: 620, height: 400 } }));
      await done();
      await waitFor(() => expect(renderers[0].moves).toHaveLength(1));
      // Shrunk by the legend at most a little: framed by the old normalization, the box measured hundreds of times its size
      expect(renderers[0].moves[0].ratio).toBeGreaterThanOrEqual(1);
      expect(renderers[0].moves[0].ratio).toBeLessThan(2);
    } finally {
      stale.on = false;
      stale.undrawn = false;
      vi.restoreAllMocks();
    }
  });

  it("a viewBox mounted on a hidden stage moves clear of the legend once the stage shows", async () => {
    const size = { width: 0, height: 0 };
    const observers: (() => void)[] = [];
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(report: () => void) {
          observers.push(report);
        }
        observe() {}
        disconnect() {}
      },
    );
    const stage = (el: Element) => el.classList.contains("gu-graph-stage");
    Object.defineProperty(HTMLElement.prototype, "clientWidth", {
      configurable: true,
      get() {
        return stage(this) ? size.width : 0;
      },
    });
    Object.defineProperty(HTMLElement.prototype, "clientHeight", {
      configurable: true,
      get() {
        return stage(this) ? size.height : 0;
      },
    });
    const legend = { left: 12, top: 440, right: 172, bottom: 588 };
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      const none = { left: 0, top: 0, right: 0, bottom: 0 };
      const r = this.classList.contains("gu-legend") ? legend : stage(this) ? { left: 0, top: 0, right: size.width, bottom: size.height } : none;
      return { ...r, x: r.left, y: r.top, width: r.right - r.left, height: r.bottom - r.top, toJSON: () => r } as DOMRect;
    });
    try {
      render(ui({ ...placed, layout: "given", viewBox: { width: 620, height: 400 } }));
      await done();
      await waitFor(() => expect(renderers).toHaveLength(1));
      await new Promise((r) => setTimeout(r, 20));
      expect(renderers[0].moves).toEqual([]);
      size.width = 800;
      size.height = 600;
      act(() => observers.forEach((report) => report()));
      await waitFor(() => expect(renderers[0].moves).toHaveLength(1));
      expect(renderers[0].moves[0].ratio).toBeGreaterThanOrEqual(1);
      expect(renderers[0].moves[0]).not.toEqual({ x: 0.5, y: 0.5, ratio: 1, angle: 0 });
    } finally {
      delete (HTMLElement.prototype as { clientWidth?: number }).clientWidth;
      delete (HTMLElement.prototype as { clientHeight?: number }).clientHeight;
      vi.unstubAllGlobals();
      vi.restoreAllMocks();
    }
  });

  it("a viewBox clear of the floats fits again when a drawer opens over its foot", async () => {
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(800);
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      const r = this.classList.contains("gu-graph-stage") ? { left: 0, top: 0, right: 800, bottom: 600 } : { left: 0, top: 0, right: 0, bottom: 0 };
      return { ...r, x: r.left, y: r.top, width: r.right - r.left, height: r.bottom - r.top, toJSON: () => r } as DOMRect;
    });
    const at = (cover: number) => (
      <ViewCoverContext.Provider value={cover}>{ui({ ...placed, layout: "given", viewBox: { width: 620, height: 400 } })}</ViewCoverContext.Provider>
    );
    try {
      const view = render(at(0));
      await done();
      await waitFor(() => expect(renderers).toHaveLength(1));
      await new Promise((r) => setTimeout(r, 20));
      // Clear of every float: Sigma's own frame, not moved
      expect(renderers[0].moves).toEqual([]);
      view.rerender(at(200));
      await waitFor(() => expect(renderers[0].moves).toHaveLength(1));
      expect(renderers[0].moves[0].ratio).toBeGreaterThan(1);
    } finally {
      vi.restoreAllMocks();
    }
  });
});

describe("GraphView anchored placement", () => {
  // kosmeo places an expansion's new nodes: its run answers at once
  beforeEach(() => void (engineEarly.on = true));

  it("keeps every node shown before where it was and lays the new ones out around the anchor", async () => {
    const { before } = await update({}, { ...expanded("monica", ["laurie", "peter"]), anchorId: "monica" });
    for (const [id, at] of before) expect(positions().get(id)).toEqual(at);
    const monica = graph!.getNodeAttributes("monica");
    for (const id of ["laurie", "peter"]) expect(distance(graph!.getNodeAttributes(id), monica)).toBeLessThan(200);
    expect(engineRuns.map((r) => [r.preset, r.warm?.anchor])).toEqual([["classic", "monica"]]);
  });

  it("keeps them through a worker layout, which hands positions back rounded", async () => {
    const view = render(ui({ layout: "classic" }));
    await waitFor(() => expect(runs).toHaveLength(1));
    act(() => runs[0].stop());
    await done();
    const before = positions();
    view.rerender(ui({ layout: "classic", ...expanded("monica", ["laurie"]), anchorId: "monica" }));
    await waitFor(() => expect(runs).toHaveLength(2));
    act(() => runs[1].stop());
    await done();
    for (const [id, at] of before) expect(positions().get(id)).toEqual(at);
  });

  it("a layout change after an anchored run lays the kept nodes out again: none stays fixed", async () => {
    const anchored = { ...expanded("monica", ["laurie"]), anchorId: "monica" };
    const { view, before } = await update({}, anchored);
    expect(graph!.getNodeAttribute("richard", "fixed")).toBe(true);
    view.rerender(ui({ ...anchored, layout: "random" }));
    await done();
    expect(graph!.getNodeAttribute("richard", "fixed")).toBeFalsy();
    expect(positions().get("richard")).not.toEqual(before.get("richard"));
  });

  it("keeps them under StrictMode", async () => {
    const { before } = await update({}, { ...expanded("monica", ["laurie"]), anchorId: "monica" }, true);
    for (const [id, at] of before) expect(positions().get(id)).toEqual(at);
  });

  it("lays a result out afresh without an anchor", async () => {
    const { before } = await update({ layout: "random" }, { layout: "random", ...expanded("monica", ["laurie", "peter"]) });
    expect(positions().get("richard")).not.toEqual(before.get("richard"));
  });

  it("keeps the positions across a running state between the two results", async () => {
    const view = render(ui({}));
    await done();
    const before = positions();
    view.rerender(ui({ placeholder: <p>Running</p> }));
    view.rerender(ui({ ...expanded("monica", ["laurie"]), anchorId: "monica" }));
    await done();
    for (const [id, at] of before) expect(positions().get(id)).toEqual(at);
  });
});

describe("GraphView relayout none", () => {
  it("applies an edit without a layout: old nodes stay, a new one goes next to its neighbour", async () => {
    const { before } = await update({}, { ...expanded("monica", ["laurie"]), relayout: "none" });
    for (const [id, at] of before) expect(positions().get(id)).toEqual(at);
    const monica = graph!.getNodeAttributes("monica");
    expect(distance(graph!.getNodeAttributes("laurie"), monica)).toBeLessThanOrEqual(8 * monica.size);
  });

  it("puts a new node at its position hint", async () => {
    await update({}, { ...expanded("monica", ["laurie"], { laurie: { position: { x: 3, y: 4 } } }), relayout: "none" });
    expect(positions().get("laurie")).toEqual({ x: 3, y: 4 });
  });

  it("applies a changed caption without moving anything", async () => {
    const renamed = { ...base, nodes: base.nodes.map((n) => (n.id === "gavin" ? person("gavin", { properties: { name: "Gavin B." } }) : n)) };
    const { before } = await update({}, { ...renamed, relayout: "none" });
    expect(positions()).toEqual(before);
    expect(graph!.getNodeAttribute("gavin", "label")).toBe("Gavin B.");
  });

  it("lays the first result out", async () => {
    render(ui({ relayout: "none" }));
    await done();
    expect(new Set([...positions().values()].map(({ x, y }) => `${x},${y}`)).size).toBe(base.nodes.length);
  });
});

describe("GraphView camera", () => {
  // jsdom lays nothing out: the stage gets a size, so a fit really runs
  beforeEach(() => {
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(800);
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      return DOMRect.fromRect(this.classList.contains("gu-graph-stage") ? { x: 0, y: 0, width: 800, height: 600 } : { width: 0, height: 0 });
    });
  });
  afterEach(() => vi.restoreAllMocks());

  const zoomed = { x: 0.31, y: 0.64, ratio: 0.42, angle: 0 };
  /** The user zooms and pans; Sigma draws a frame. */
  const zoom = (fake: Fake) => {
    Object.assign(fake.camera, zoomed);
    fake.frame();
  };
  /** The base result with one new node and a changed property. */
  function edited(): GraphData {
    const next = expanded("monica", ["laurie"]);
    next.nodes = next.nodes.map((n) => (n.id === "gavin" ? person("gavin", { properties: { name: "Gavin", title: "CEO" } }) : n));
    return next;
  }
  const fitted = async (index: number) => waitFor(() => expect(renderers[index]?.moves.length).toBeGreaterThan(0));

  it("fits the first result", async () => {
    render(ui({}));
    await fitted(0);
  });

  it("an edit keeps the camera and framing where the user left them, without a fit", async () => {
    const view = render(ui({}));
    await fitted(0);
    zoom(renderers[0]);
    const before = positions();
    const old = graph;
    view.rerender(ui({ ...edited(), relayout: "none" }));
    await waitFor(() => expect(graph).not.toBe(old));
    await done();
    const [first, next] = renderers;
    // Only the view taken over, no fit after it
    expect(next.moves).toEqual([zoomed]);
    expect(next.custom).toEqual(first.bbox);
    for (const [id, at] of before) expect(positions().get(id)).toEqual(at);
    expect(graph!.hasNode("laurie")).toBe(true);
  });

  it("an edit keeps them across a running state in between", async () => {
    const view = render(ui({}));
    await fitted(0);
    zoom(renderers[0]);
    const before = positions();
    view.rerender(ui({ placeholder: <p>Running</p> }));
    expect(document.querySelector(".gu-graph-stage")).toBeNull();
    view.rerender(ui({ ...edited(), relayout: "none" }));
    await waitFor(() => expect(renderers).toHaveLength(2));
    await done();
    expect(renderers[1].moves).toEqual([zoomed]);
    expect(renderers[1].custom).toEqual(renderers[0].bbox);
    for (const [id, at] of before) expect(positions().get(id)).toEqual(at);
  });

  it("an update with a layout fits again, on its own framing", async () => {
    const view = render(ui({}));
    await fitted(0);
    zoom(renderers[0]);
    view.rerender(ui({ ...expanded("monica", ["laurie"]) }));
    await fitted(1);
    expect(renderers[1].moves).not.toContainEqual(zoomed);
    expect(renderers[1].custom).toBeNull();
  });

  it("a switch between circular and random fits each new layout", async () => {
    const view = render(ui({ layout: "circular" }));
    await fitted(0);
    view.rerender(ui({ layout: "random" }));
    await fitted(1);
    view.rerender(ui({ layout: "circular" }));
    await fitted(2);
  });

  it("an edit after a result that never drew takes over that result's view, not the one before it", async () => {
    const view = render(ui({}));
    await fitted(0);
    zoom(renderers[0]);
    // The next result is fitted, and replaced before Sigma draws a frame of it
    view.rerender(ui({ ...expanded("monica", ["laurie"]) }));
    await fitted(1);
    const shown = { ...renderers[1].camera };
    view.rerender(ui({ ...edited(), relayout: "none" }));
    await waitFor(() => expect(renderers).toHaveLength(3));
    await done();
    expect(renderers[2].moves[0]).toEqual(shown);
    expect(renderers[2].moves).not.toContainEqual(zoomed);
    expect(renderers[2].custom).toEqual(renderers[1].bbox);
  });

  it("an edit right after a result whose renderer never took it is fitted, not given the view before", async () => {
    const view = render(ui({}));
    await fitted(0);
    zoom(renderers[0]);
    view.rerender(ui({ ...expanded("monica", ["laurie"]) }));
    view.rerender(ui({ ...edited(), relayout: "none" }));
    await waitFor(() => expect(renderers).toHaveLength(2));
    await fitted(1);
    expect(renderers[1].moves).not.toContainEqual(zoomed);
    expect(renderers[1].custom).toBeNull();
  });

  it("an edit during the view's own ease (the fit after a worker layout) takes over where that ease ends", async () => {
    const view = render(ui({ layout: "classic" }));
    await waitFor(() => expect(runs).toHaveLength(1));
    eases.hold = true;
    act(() => runs[0].stop());
    await waitFor(() => expect(eases.targets).toHaveLength(1));
    // Sigma draws a frame mid-ease
    Object.assign(renderers[0].camera, { x: 0.4, y: 0.45 });
    renderers[0].frame();
    eases.hold = false;
    view.rerender(ui({ layout: "classic", ...edited(), relayout: "none" }));
    await waitFor(() => expect(renderers).toHaveLength(2));
    await waitFor(() => expect(renderers[1].moves.length).toBeGreaterThan(0));
    expect(renderers[1].moves[0]).toMatchObject(eases.targets[0]);
  });

  it("two edits in quick succession keep the camera: the second takes over the view the first was placed from", async () => {
    const view = render(ui({}));
    await fitted(0);
    zoom(renderers[0]);
    const first = edited();
    view.rerender(ui({ ...first, relayout: "none" }));
    // A second edit before the renderer took the first
    view.rerender(ui({ nodes: [...first.nodes], edges: first.edges, relayout: "none" }));
    await waitFor(() => expect(renderers).toHaveLength(2));
    await done();
    expect(renderers[1].moves).toEqual([zoomed]);
  });

  it("an edit during a zoom button's ease takes over where that zoom ends", async () => {
    const view = render(ui({}));
    await fitted(0);
    Object.assign(renderers[0].camera, { ratio: 0.9 });
    eases.hold = true;
    fireEvent.click(screen.getByRole("button", { name: "Zoom in" }));
    await waitFor(() => expect(eases.targets).toHaveLength(1));
    renderers[0].frame();
    eases.hold = false;
    view.rerender(ui({ ...edited(), relayout: "none" }));
    await waitFor(() => expect(renderers).toHaveLength(2));
    await waitFor(() => expect(renderers[1].moves.length).toBeGreaterThan(0));
    expect(renderers[1].moves[0].ratio).toBeCloseTo(0.9 / 1.5, 9);
  });

  it("under StrictMode an edit after a running state keeps the camera, though the effect runs twice", async () => {
    const view = render(ui({}, true));
    await waitFor(() => expect(renderers.at(-1)?.moves.length).toBeGreaterThan(0));
    zoom(renderers.at(-1)!);
    view.rerender(ui({ placeholder: <p>Running</p> }, true));
    const before = renderers.length;
    view.rerender(ui({ ...edited(), relayout: "none" }, true));
    await waitFor(() => expect(renderers.length).toBeGreaterThan(before));
    await done();
    await waitFor(() => expect(renderers.at(-1)!.moves.length).toBeGreaterThan(0));
    expect(renderers.at(-1)!.moves).toEqual([zoomed]);
  });
});

describe("the renderer's wait for an early kosmeo run", () => {
  it("a fixed budget waits that long; 0 never waits", async () => {
    const { swapBudget } = await import("../../src/graph/GraphView.js");
    expect(swapBudget(400, undefined, 0, 36_004)).toEqual({ wait: 400 });
    expect(swapBudget(0, 0.02, 0, 36_004)).toEqual({ swapped: "no wait set" });
  });

  it("auto waits for kosmeo's predicted rest when it is under a refresh's cost, with a margin, and not without a run to predict from", async () => {
    const { swapBudget } = await import("../../src/graph/GraphView.js");
    expect(swapBudget("auto", undefined, 0, 36_004)).toEqual({ swapped: "no earlier run to predict from" });
    // 36,004 edges: a refresh is predicted at 5.5 µs an edge, 198 ms; kosmeo at 30 µs an edge is 1,080 ms in all
    expect(swapBudget("auto", 0.03, 950, 36_004)).toEqual({ wait: (0.03 * 36_004 - 950) * 1.25 + 50 });
    expect(swapBudget("auto", 0.03, 100, 36_004)).toEqual({ swapped: "kosmeo 980 ms to go, a refresh 198 ms" });
  });
});

describe("GraphView with positionOf", () => {
  const cities = citiesGraph();
  const people = peopleInCities();
  const onMap = { positionOf: locationOf } satisfies Partial<GraphViewProps>;
  const place = (longitude: number, latitude: number) => ({ location: { $point: { crs: "wgs-84", longitude, latitude } } });

  /** The view once kosmeo's first run, if it starts one, has stopped. */
  async function shown(props: Partial<GraphViewProps>) {
    const view = render(ui(props));
    await waitFor(() => expect(graph).not.toBeNull());
    act(() => runs.forEach((run) => run.stop()));
    await done();
    return view;
  }

  it("draws a graph of located nodes at once, without a layout", async () => {
    await shown({ ...cities, ...onMap, layout: "classic" });

    expect(engineRuns).toHaveLength(0);
    const at = positions();
    expect(at.get("Berlin")!.x).toBeGreaterThan(at.get("Amsterdam")!.x);
    expect(at.get("Oslo")!.y).toBeGreaterThan(at.get("Berlin")!.y);
  });

  it("lays out the nodes without a location with classic, which holds the located ones, and says nothing", async () => {
    await shown({ ...people, ...onMap, layout: "classic" });

    const { preset, warm } = engineRuns[0];
    expect(preset).toBe("classic");
    expect(warm).toMatchObject({ placeNew: true, anchor: null });
    expect(warm!.holds).toBeUndefined();
    expect([...warm!.previous.keys()].sort()).toEqual(cities.nodes.map((n) => n.id).sort());
    expect(screen.queryByText(/can't hold located nodes/)).toBeNull();
  });

  it("draws with classic under a layout that can't hold located nodes, and says so", async () => {
    await shown({ ...people, ...onMap, layout: "tree" });

    expect(engineRuns[0]).toMatchObject({ preset: "classic", warm: { placeNew: true } });
    expect(screen.getByText(VIEW_NOTES.locatedLayout("tree"))).toBeInTheDocument();
  });

  it("says nothing of the layout when every node is located: none runs", async () => {
    await shown({ ...cities, ...onMap, layout: "tree" });

    expect(engineRuns).toHaveLength(0);
    expect(screen.queryByText(VIEW_NOTES.locatedLayout("tree"))).toBeNull();
  });

  it("runs a layout listed as holding located nodes in 2D with them pinned, as stress and multilevel will be", async () => {
    const { LOCATED_LAYOUTS } = await import("../../src/graph3d/names.js");
    const before = LOCATED_LAYOUTS.multilevel;
    LOCATED_LAYOUTS.multilevel = ["2d", "3d"];
    try {
      await shown({ ...people, ...onMap, layout: "multilevel" });
    } finally {
      LOCATED_LAYOUTS.multilevel = before;
    }

    const { preset, warm } = engineRuns[0];
    expect(preset).toBe("multilevel");
    expect(warm).toMatchObject({ holds: true, placeNew: false, anchor: null });
    expect([...warm!.pinned].sort()).toEqual(cities.nodes.map((n) => n.id).sort());
    expect(screen.queryByText(/can't hold located nodes/)).toBeNull();
  });

  it("keeps every located node at its place through that layout", async () => {
    await shown({ ...people, ...onMap });

    const { previous } = engineRuns[0].warm!;
    for (const [id, at] of previous) expect(positions().get(id), id).toEqual(at);
  });

  it("is the plain layout when no node has a location", async () => {
    await shown({ ...onMap, layout: "multilevel" });

    expect(engineRuns).toMatchObject([{ preset: "multilevel", warm: null }]);
  });

  it("keeps the map and the nodes on it through an expansion", async () => {
    const view = await shown({ ...people, ...onMap });
    const before = positions();
    const old = graph;
    const more = {
      nodes: [...people.nodes, person("Django"), { ...person("Seville"), properties: place(-5.9845, 37.3891) }],
      edges: [...people.edges, knows("Gus", "Django")],
    };

    view.rerender(ui({ ...more, ...onMap, anchorId: "Gus" }));
    await waitFor(() => expect(graph).not.toBe(old));
    act(() => runs.forEach((run) => run.stop()));
    await done();

    for (const [id, at] of before) expect(distance(positions().get(id)!, at), id).toBeLessThan(1e-3);
    expect([...engineRuns.at(-1)!.warm!.previous.keys()]).toContain("Seville");
    expect([...engineRuns.at(-1)!.warm!.previous.keys()]).not.toContain("Django");
  });

  it("lays the graph out again when positionOf comes or goes", async () => {
    const view = await shown({ ...people, layout: "multilevel" });

    view.rerender(ui({ ...people, ...onMap, layout: "multilevel" }));
    await waitFor(() => expect(engineRuns).toHaveLength(2));
    view.rerender(ui({ ...people, layout: "multilevel" }));
    await waitFor(() => expect(engineRuns).toHaveLength(3));

    expect(engineRuns.map((run) => run.warm === null)).toEqual([true, false, true]);
  });

  it("draws the kind of coordinate system most nodes have, and says how many are in the other", async () => {
    const desk = { id: "desk", labels: ["Desk"], properties: { location: { $point: { crs: "cartesian", x: 1, y: 2 } } } };

    await shown({ nodes: [...cities.nodes, desk], edges: cities.edges, ...onMap });

    expect(screen.getByText(VIEW_NOTES.elsewhere(1))).toBeInTheDocument();
    expect(engineRuns[0].warm!.previous.has("desk")).toBe(false);
  });

  it("leaves the 2.5D layers out", async () => {
    await shown({ ...people, ...onMap, hide: "auto" });

    expect(engineRuns[0].layers).toBeNull();
  });
});
