import { MultiDirectedGraph } from "graphology";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { PLACED_LABELS_MAX } from "../../src/graph/labels.js";
import { DARK } from "../../src/theme/palette.js";

// jsdom has no WebGL: a Sigma that keeps node states is enough for the label placement
vi.mock("@sigma/node-border", () => ({ layerBorder: () => ({}) }));
vi.mock("sigma/rendering", () => ({
  extremityArrow: () => ({}),
  layerPlain: () => ({}),
  pathCurved: () => ({}),
  pathLine: () => ({}),
  pathLoop: () => ({}),
  sdfCircle: () => ({}),
  sdfSquare: () => ({}),
  sdfDiamond: () => ({}),
  sdfTriangle: () => ({}),
}));
vi.mock("sigma", () => ({
  default: class {
    states = new Map<string, Record<string, unknown>>();
    refreshes: unknown[] = [];
    // As Sigma does: graph handlers bound in the constructor, which then ends in a full refresh
    bound: (opts?: unknown) => unknown;
    // The graph and the private helpers that hold it, as Sigma 4.0.6 has them
    graph: unknown;
    edgeGroups: { graph: unknown };
    internals: { dragManager: { graph: unknown; clear: () => void } };
    constructor(graph: unknown) {
      this.graph = graph;
      this.edgeGroups = { graph };
      this.internals = { dragManager: { graph, clear: vi.fn() } };
      this.bound = this.refresh.bind(this);
      this.refresh();
    }
    // As Sigma does: the new graph in, its handlers bound, then a full refresh; states of shared ids kept
    setGraph(graph: unknown) {
      this.graph = graph;
      this.refresh();
      return this;
    }
    // As Sigma's camera does: setState emits "updated" to its listeners at once
    camera = (() => {
      const listeners = new Set<() => void>();
      let state = { x: 0.5, y: 0.5, ratio: 1, angle: 0 };
      return {
        on(event: string, fn: () => void) {
          if (event === "updated") listeners.add(fn);
        },
        removeListener(_event: string, fn: () => void) {
          listeners.delete(fn);
        },
        cancelAnimation() {},
        setState: vi.fn((next: Partial<typeof state>) => {
          state = { ...state, ...next };
          listeners.forEach((fn) => fn());
        }),
        getState: () => state,
      };
    })();
    customBBox: unknown = "last";
    setCustomBBox(bbox: unknown) {
      this.customBBox = bbox;
    }
    refresh(opts?: unknown) {
      this.refreshes.push(opts ?? "full");
      return this;
    }
    handlers = new Map<string, (event: { node: string }) => void>();
    on(event: string, fn: (event: { node: string }) => void) {
      this.handlers.set(event, fn);
    }
    getCamera() {
      return this.camera;
    }
    getDimensions() {
      return { width: 800, height: 600 };
    }
    settings = new Map<string, unknown>([
      ["stagePadding", 30],
      ["itemSizesReference", "screen"],
    ]);
    getSetting(key: string) {
      return this.settings.get(key);
    }
    setSetting(key: string, value: unknown) {
      this.settings.set(key, value);
    }
    getNodeDisplayData() {
      return { size: 5 };
    }
    graphToViewport(p: { x: number; y: number }) {
      return p;
    }
    scaleSize(size: number) {
      return size;
    }
    getNodeState(node: string) {
      return this.states.get(node) ?? {};
    }
    setNodeState(node: string, state: Record<string, unknown>) {
      this.states.set(node, { ...this.getNodeState(node), ...state });
    }
    edgeStates = new Map<string, Record<string, unknown>>();
    setEdgeState(edge: string, state: Record<string, unknown>) {
      this.edgeStates.set(edge, { ...this.edgeStates.get(edge), ...state });
    }
  },
}));

let frames: FrameRequestCallback[] = [];
beforeEach(() => {
  frames = [];
  vi.stubGlobal("requestAnimationFrame", (fn: FrameRequestCallback) => frames.push(fn));
  vi.stubGlobal("cancelAnimationFrame", () => {});
});
afterEach(() => vi.unstubAllGlobals());

const flush = () => {
  const due = frames;
  frames = [];
  due.forEach((fn) => fn(0));
};

describe("label placement and hidden nodes", () => {
  it("places the labels again when the hidden set changes, also at the same size", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const graph = new MultiDirectedGraph();
    graph.addNode("A", { x: 100, y: 100, label: "Richard" });
    graph.addNode("B", { x: 400, y: 300, label: "Gilfoyle" });
    const { sigma, select, placeLabels } = createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const side = (node: string) => (sigma as unknown as { getNodeState(n: string): { labelSide?: string } }).getNodeState(node).labelSide;
    placeLabels(true);
    flush();
    select(null, { hidden: new Set(["A"]) });
    flush();
    expect(side("A")).toBe("none");
    expect(side("B")).not.toBe("none");
    select(null, { hidden: new Set(["B"]) });
    flush();
    expect(side("A")).not.toBe("none");
    expect(side("B")).toBe("none");
  });

  it("above PLACED_LABELS_MAX places a match's captions only, clear of each other, and gives them back with the match", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const graph = new MultiDirectedGraph();
    for (let i = 0; i <= PLACED_LABELS_MAX; i++) graph.addNode(`n${i}`, { x: 700, y: 500, label: `Node ${i}` });
    // B sits where A's caption would go on the right
    graph.addNode("A", { x: 300, y: 300, label: "Richard" });
    graph.addNode("B", { x: 320, y: 300, label: "Gilfoyle" });
    const { sigma, select, placeLabels } = createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const side = (node: string) => (sigma as unknown as { getNodeState(n: string): { labelSide?: string } }).getNodeState(node).labelSide ?? "auto";
    placeLabels(true);
    flush();
    expect([side("A"), side("B"), side("n0")]).toEqual(["auto", "auto", "auto"]);
    select(null, { match: { nodes: new Set(["A", "B"]), edges: new Set() } });
    flush();
    expect([side("A"), side("B"), side("n0")]).toEqual(["left", "right", "auto"]);
    // Again after a move
    graph.setNodeAttribute("B", "x", 280);
    sigma.getCamera().setState({ ratio: 0.5 });
    flush();
    expect([side("A"), side("B")]).toEqual(["right", "left"]);
    select(null);
    flush();
    expect([side("A"), side("B"), side("n0")]).toEqual(["auto", "auto", "auto"]);
  });

  it("draws the keyboard cursor as a hover: its neighbourhood lit, the rest dimmed, also next to a selection", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const graph = new MultiDirectedGraph();
    for (const id of ["A", "B", "C", "D"]) graph.addNode(id, { x: 0, y: 0, label: id });
    graph.addEdgeWithKey("ab", "A", "B");
    graph.addEdgeWithKey("cd", "C", "D");
    const { sigma, select, cursor } = createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const state = (node: string) => (sigma as unknown as { getNodeState(n: string): Record<string, unknown> }).getNodeState(node);
    cursor("A");
    expect(["A", "B", "C", "D"].map((n) => [state(n).isCursor, state(n).isDimmed])).toEqual([
      [true, false],
      [false, false],
      [false, true],
      [false, true],
    ]);
    // A selection keeps its ring, and the cursor's neighbourhood stays lit beside it
    select("C");
    expect(["A", "B", "C", "D"].map((n) => [state(n).isSelected, state(n).isDimmed])).toEqual([
      [false, false],
      [false, false],
      [true, false],
      [false, false],
    ]);
    select(null);
    cursor(null);
    expect(["A", "B", "C", "D"].map((n) => [state(n).isCursor, state(n).isDimmed])).toEqual([
      [false, false],
      [false, false],
      [false, false],
      [false, false],
    ]);
  });

  it("a selected relationship is lit and marked, its two ends stay, the rest dims; a hover then lights nothing", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const graph = new MultiDirectedGraph();
    for (const id of ["A", "B", "C"]) graph.addNode(id, { x: 0, y: 0, label: id });
    graph.addEdgeWithKey("ab", "A", "B");
    graph.addEdgeWithKey("bc", "B", "C");
    const { sigma, select } = createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const fake = sigma as unknown as {
      getNodeState(n: string): Record<string, unknown>;
      edgeStates: Map<string, Record<string, unknown>>;
      handlers: Map<string, (e: { node: string }) => void>;
    };
    const nodes = () => ["A", "B", "C"].map((n) => [fake.getNodeState(n).isSelected, fake.getNodeState(n).isDimmed]);
    const edges = () => ["ab", "bc"].map((e) => [fake.edgeStates.get(e)?.isLit, fake.edgeStates.get(e)?.isPointed, fake.edgeStates.get(e)?.isDimmed]);
    select("ab");
    expect(nodes()).toEqual([
      [false, false],
      [false, false],
      [false, true],
    ]);
    expect(edges()).toEqual([
      [true, true, false],
      [false, false, true],
    ]);
    fake.handlers.get("enterNode")!({ node: "C" });
    expect(nodes()).toEqual([
      [false, false],
      [false, false],
      [false, true],
    ]);
    // Cleared, the hover still resting on C lights its neighbourhood
    select(null);
    expect(edges()).toEqual([
      [false, false, true],
      [true, false, false],
    ]);
  });

  it("a cursor on a relationship lights that one and its ends, not the node's other relationships, and keeps the node's mark", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const graph = new MultiDirectedGraph();
    for (const id of ["A", "B", "C"]) graph.addNode(id, { x: 0, y: 0, label: id });
    graph.addEdgeWithKey("ab", "A", "B");
    graph.addEdgeWithKey("ac", "A", "C");
    const { sigma, cursor } = createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const fake = sigma as unknown as { getNodeState(n: string): Record<string, unknown>; edgeStates: Map<string, Record<string, unknown>> };
    cursor("A", "ac");
    expect(["A", "B", "C"].map((n) => [fake.getNodeState(n).isCursor, fake.getNodeState(n).isDimmed])).toEqual([
      [true, false],
      [false, true],
      [false, false],
    ]);
    expect(["ab", "ac"].map((e) => [fake.edgeStates.get(e)?.isLit, fake.edgeStates.get(e)?.isPointed])).toEqual([
      [false, false],
      [true, true],
    ]);
    // Back on the node: its whole neighbourhood lit again
    cursor("A");
    expect(["ab", "ac"].map((e) => [fake.edgeStates.get(e)?.isLit, fake.edgeStates.get(e)?.isPointed])).toEqual([
      [true, false],
      [true, false],
    ]);
  });

  it("with the node selected, a cursor on one of its relationships lights that one only; the node keeps its ring", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const graph = new MultiDirectedGraph();
    for (const id of ["A", "B", "C"]) graph.addNode(id, { x: 0, y: 0, label: id });
    graph.addEdgeWithKey("ab", "A", "B");
    graph.addEdgeWithKey("ac", "A", "C");
    const { sigma, select, cursor } = createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const fake = sigma as unknown as { getNodeState(n: string): Record<string, unknown>; edgeStates: Map<string, Record<string, unknown>> };
    select("A");
    cursor("A", "ac");
    expect(["ab", "ac"].map((e) => [fake.edgeStates.get(e)?.isLit, fake.edgeStates.get(e)?.isDimmed])).toEqual([
      [false, true],
      [true, false],
    ]);
    expect(["A", "B", "C"].map((n) => [fake.getNodeState(n).isSelected, fake.getNodeState(n).isDimmed])).toEqual([
      [true, false],
      [false, true],
      [false, false],
    ]);
    // Back on the node: the selection's neighbourhood lit again
    cursor("A");
    expect(["ab", "ac"].map((e) => fake.edgeStates.get(e)?.isLit)).toEqual([true, true]);
  });

  it("a selected or cursor id the graph does not have leaves hovering to light the hovered node's neighbourhood", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const graph = new MultiDirectedGraph();
    for (const id of ["A", "B", "C"]) graph.addNode(id, { x: 0, y: 0, label: id });
    graph.addEdgeWithKey("ab", "A", "B");
    const { sigma, select, cursor } = createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const fake = sigma as unknown as { getNodeState(n: string): Record<string, unknown>; handlers: Map<string, (e: { node: string }) => void> };
    const dimmed = () => ["A", "B", "C"].map((n) => fake.getNodeState(n).isDimmed);
    select("gone");
    fake.handlers.get("enterNode")!({ node: "A" });
    expect(dimmed()).toEqual([false, false, true]);
    select(null);
    cursor("gone");
    fake.handlers.get("enterNode")!({ node: "C" });
    expect(dimmed()).toEqual([true, true, false]);
  });

  it("skips Sigma's own first refresh; swap() of its first graph runs it scheduled, and handlers bound in the constructor still refresh", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const graph = new MultiDirectedGraph();
    graph.addNode("A", { x: 0, y: 0, label: "A" });
    const { sigma, swap } = createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const fake = sigma as unknown as { refreshes: unknown[]; bound: (opts?: unknown) => unknown };
    expect(fake.refreshes).toEqual([]);
    swap(graph);
    expect(fake.refreshes).toEqual([{ schedule: true }]);
    fake.bound({ partialGraph: { nodes: ["A"] } });
    expect(fake.refreshes).toHaveLength(2);
  });

  it("swaps another graph into the same Sigma: one scheduled refresh, every state written again, camera and framing reset", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const first = new MultiDirectedGraph();
    for (const id of ["A", "B"]) first.addNode(id, { x: 0, y: 0, label: id });
    first.addEdgeWithKey("ab", "A", "B");
    const { sigma, swap, select } = createRenderer(first, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const fake = sigma as unknown as {
      refreshes: unknown[];
      graph: unknown;
      edgeGroups: { graph: unknown };
      internals: { dragManager: { graph: unknown } };
      camera: { setState: ReturnType<typeof vi.fn> };
      customBBox: unknown;
      getNodeState(n: string): Record<string, unknown>;
    };
    swap(first);
    select("A");
    expect(fake.getNodeState("B").isDimmed).toBe(false);
    expect(fake.getNodeState("A").isSelected).toBe(true);
    // The next result shares A and B; the selection was the last graph's
    const next = new MultiDirectedGraph();
    for (const id of ["A", "B", "C"]) next.addNode(id, { x: 0, y: 0, label: id });
    fake.refreshes.length = 0;
    swap(next);
    expect(fake.graph).toBe(next);
    expect(fake.edgeGroups.graph).toBe(next);
    expect(fake.internals.dragManager.graph).toBe(next);
    expect(fake.refreshes).toEqual([{ schedule: true }]);
    expect(["A", "B", "C"].map((n) => fake.getNodeState(n).isSelected)).toEqual([false, false, false]);
    expect(fake.camera.setState).toHaveBeenLastCalledWith({ x: 0.5, y: 0.5, ratio: 1, angle: 0 });
    expect(fake.customBBox).toBeNull();
  });

  it("a match fades every node and edge outside it, and lights its own, also next to a selection", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const graph = new MultiDirectedGraph();
    for (const id of ["A", "B", "C"]) graph.addNode(id, { x: 0, y: 0, label: id });
    graph.addEdgeWithKey("ab", "A", "B");
    graph.addEdgeWithKey("bc", "B", "C");
    const { sigma, select } = createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const fake = sigma as unknown as { getNodeState(n: string): Record<string, unknown>; edgeStates: Map<string, Record<string, unknown>> };
    select("C", { match: { nodes: new Set(["A", "B"]), edges: new Set(["ab"]) } });
    expect(["A", "B", "C"].map((n) => [fake.getNodeState(n).isMatched, fake.getNodeState(n).isFaded])).toEqual([
      [true, false],
      [true, false],
      [false, true],
    ]);
    expect(fake.getNodeState("C").isSelected).toBe(true);
    expect(["ab", "bc"].map((e) => [fake.edgeStates.get(e)!.isMatched, fake.edgeStates.get(e)!.isFaded])).toEqual([
      [true, false],
      [false, true],
    ]);
    select(null, {});
    expect(["A", "B", "C"].map((n) => fake.getNodeState(n).isFaded)).toEqual([false, false, false]);
  });

  it("a match outside the selection's neighbourhood is never dimmed, nor by a hover; the search still dims it", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const graph = new MultiDirectedGraph();
    // A path of 4 hops, A to E, and F off it on C
    for (const id of ["A", "B", "C", "D", "E", "F"]) graph.addNode(id, { x: 0, y: 0, label: id });
    for (const [s, t] of ["AB", "BC", "CD", "DE", "CF"]) graph.addEdgeWithKey(`${s}${t}`.toLowerCase(), s, t);
    const { sigma, select } = createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const fake = sigma as unknown as {
      getNodeState(n: string): Record<string, unknown>;
      edgeStates: Map<string, Record<string, unknown>>;
      handlers: Map<string, (e: { node: string }) => void>;
    };
    const match = { nodes: new Set(["A", "B", "C", "D", "E"]), edges: new Set(["ab", "bc", "cd", "de"]) };
    const dimmed = () => ["A", "B", "C", "D", "E", "F"].map((n) => fake.getNodeState(n).isDimmed);
    select("A", { many: new Set(["E"]), match });
    expect(dimmed()).toEqual([false, false, false, false, false, true]);
    expect(["bc", "cd", "cf"].map((e) => fake.edgeStates.get(e)!.isDimmed)).toEqual([false, false, true]);
    expect(fake.getNodeState("C")).toMatchObject({ isMatched: true, isFaded: false });
    // A hover moving from node to node over a match leaves it lit
    select(null, { match });
    fake.handlers.get("enterNode")!({ node: "A" });
    fake.handlers.get("leaveNode")!({ node: "A" });
    fake.handlers.get("enterNode")!({ node: "F" });
    await Promise.resolve();
    expect(dimmed()).toEqual([false, false, false, false, false, false]);
    // The search dims what it does not match, matched or not, as GraphView's `match` says
    select("A", { many: new Set(["E"]), match, lit: new Set(["A", "E"]) });
    expect(dimmed()).toEqual([false, true, true, true, false, true]);
  });

  it("shown fades what it leaves out beside a match, or hides an edge whose ends both show", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const graph = new MultiDirectedGraph();
    for (const id of ["A", "B", "C"]) graph.addNode(id, { x: 0, y: 0, label: id });
    graph.addEdgeWithKey("ab", "A", "B");
    graph.addEdgeWithKey("bc", "B", "C");
    const { sigma, select } = createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const fake = sigma as unknown as { getNodeState(n: string): Record<string, unknown>; edgeStates: Map<string, Record<string, unknown>> };
    select(null, { faded: { nodes: new Set(["C"]), edges: new Set(["bc"]) } });
    expect(["A", "B", "C"].map((n) => fake.getNodeState(n).isFaded)).toEqual([false, false, true]);
    expect(["ab", "bc"].map((e) => fake.edgeStates.get(e)!.isFaded)).toEqual([false, true]);
    // A match's own fade and shown's add up: A is outside the match, C outside shown
    select(null, { match: { nodes: new Set(["B", "C"]), edges: new Set(["bc"]) }, faded: { nodes: new Set(["C"]), edges: new Set() } });
    expect(["A", "B", "C"].map((n) => fake.getNodeState(n).isFaded)).toEqual([true, false, true]);
    select(null, { hiddenEdges: new Set(["ab"]) });
    expect(["ab", "bc"].map((e) => fake.edgeStates.get(e)!.isHidden)).toEqual([true, false]);
    expect(["A", "B"].map((n) => fake.getNodeState(n).isHidden)).toEqual([false, false]);
    select(null, {});
    expect(fake.edgeStates.get("ab")!.isHidden).toBe(false);
  });

  it("a hover from node to node writes only the two neighbourhoods; a leave to the stage repaints all", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const graph = new MultiDirectedGraph();
    for (const id of ["A", "B", "C", "D", "E", "F"]) graph.addNode(id, { x: 0, y: 0, label: id });
    graph.addEdgeWithKey("ab", "A", "B");
    graph.addEdgeWithKey("cd", "C", "D");
    graph.addEdgeWithKey("ef", "E", "F");
    const { sigma } = createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const fake = sigma as unknown as {
      getNodeState(n: string): Record<string, unknown>;
      setNodeState(n: string, s: Record<string, unknown>): void;
      setEdgeState(e: string, s: Record<string, unknown>): void;
      handlers: Map<string, (e: { node: string }) => void>;
    };
    const enter = (node: string) => fake.handlers.get("enterNode")!({ node });
    const leave = (node: string) => fake.handlers.get("leaveNode")!({ node });
    enter("A");
    const nodes = vi.spyOn(fake, "setNodeState");
    const edges = vi.spyOn(fake, "setEdgeState");
    // Sigma reports a move from A to C as a leave and an enter, in one pointer event
    leave("A");
    enter("C");
    await Promise.resolve();
    expect(new Set(nodes.mock.calls.map(([n]) => n))).toEqual(new Set(["A", "B", "C", "D"]));
    expect(new Set(edges.mock.calls.map(([e]) => e))).toEqual(new Set(["ab", "cd"]));
    expect(["A", "B", "C", "D", "E", "F"].map((n) => fake.getNodeState(n).isDimmed)).toEqual([true, true, false, false, true, true]);
    // Leaving to the stage clears every node
    nodes.mockClear();
    leave("C");
    await Promise.resolve();
    expect(nodes.mock.calls).toHaveLength(6);
    expect(["A", "B", "C", "D", "E", "F"].map((n) => fake.getNodeState(n).isDimmed)).toEqual([false, false, false, false, false, false]);
  });

  it("a leave and an enter of the same node in one event writes nothing", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const graph = new MultiDirectedGraph();
    for (const id of ["A", "B", "C"]) graph.addNode(id, { x: 0, y: 0, label: id });
    graph.addEdgeWithKey("ab", "A", "B");
    const { sigma } = createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const fake = sigma as unknown as { setNodeState(n: string, s: object): void; handlers: Map<string, (e: { node: string }) => void> };
    fake.handlers.get("enterNode")!({ node: "A" });
    const writes = vi.spyOn(fake, "setNodeState");
    fake.handlers.get("leaveNode")!({ node: "A" });
    fake.handlers.get("enterNode")!({ node: "A" });
    await Promise.resolve();
    expect(writes).not.toHaveBeenCalled();
  });

  describe("a hover move leaves every state as a full paint of the same moment", () => {
    // A graph with two groups, so a move crosses from one neighbourhood to another
    const build = () => {
      const graph = new MultiDirectedGraph();
      for (const id of ["A", "B", "C", "D", "E", "F"]) graph.addNode(id, { x: 0, y: 0, label: id });
      graph.addEdgeWithKey("ab", "A", "B");
      graph.addEdgeWithKey("bc", "B", "C");
      graph.addEdgeWithKey("de", "D", "E");
      graph.addEdgeWithKey("ef", "E", "F");
      return graph;
    };
    type Fake = {
      getNodeState(n: string): Record<string, unknown>;
      edgeStates: Map<string, Record<string, unknown>>;
      handlers: Map<string, (e: { node: string }) => void>;
    };
    const states = (graph: MultiDirectedGraph, fake: Fake) => ({
      nodes: graph.mapNodes((n) => [n, fake.getNodeState(n)]),
      edges: graph.mapEdges((e) => [e, fake.edgeStates.get(e)]),
    });
    const cases: [string, (r: Awaited<ReturnType<typeof make>>) => void][] = [
      ["a selection", (r) => r.select("F")],
      ["a box selection", (r) => r.select(null, { many: new Set(["F", "C"]) })],
      ["the keyboard cursor", (r) => r.cursor("F")],
      ["a highlight", (r) => r.select(null, { lit: new Set(["A", "B", "E"]) })],
      ["hidden categories", (r) => r.select(null, { hidden: new Set(["F"]) })],
      ["a match", (r) => r.select(null, { match: { nodes: new Set(["A", "B"]), edges: new Set(["ab"]) } })],
      ["nothing else", () => {}],
    ];
    async function make() {
      const { createRenderer } = await import("../../src/graph/renderer.js");
      const graph = build();
      const r = createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
      return { ...r, graph, fake: r.sigma as unknown as Fake };
    }
    for (const [name, set] of cases) {
      it(`with ${name}`, async () => {
        // Moved: hover A, then straight onto D (a leave and an enter in one event)
        const moved = await make();
        set(moved);
        moved.fake.handlers.get("enterNode")!({ node: "A" });
        moved.fake.handlers.get("leaveNode")!({ node: "A" });
        moved.fake.handlers.get("enterNode")!({ node: "D" });
        await Promise.resolve();
        // Painted: the same emphasis, D hovered from the stage
        const painted = await make();
        set(painted);
        painted.fake.handlers.get("enterNode")!({ node: "D" });
        await Promise.resolve();
        expect(states(moved.graph, moved.fake)).toEqual(states(painted.graph, painted.fake));
      });
    }

    it("across a swap while hovered", async () => {
      const moved = await make();
      moved.swap(moved.graph);
      moved.fake.handlers.get("enterNode")!({ node: "A" });
      const next = build();
      moved.swap(next);
      moved.fake.handlers.get("leaveNode")!({ node: "A" });
      moved.fake.handlers.get("enterNode")!({ node: "D" });
      await Promise.resolve();
      const painted = await make();
      const fresh = build();
      painted.swap(fresh);
      painted.fake.handlers.get("enterNode")!({ node: "D" });
      await Promise.resolve();
      expect(states(next, moved.fake)).toEqual(states(fresh, painted.fake));
    });
  });

  it("frame draws as an SVG with the box: no stage padding, sizes in graph units, every caption shown; null undoes it", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const graph = new MultiDirectedGraph();
    for (const id of ["A", "B"]) graph.addNode(id, { x: 0, y: 0, label: id });
    const { sigma, frame, placeLabels } = createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const fake = sigma as unknown as { getSetting(k: string): unknown; getNodeState(n: string): Record<string, unknown> };
    frame({ width: 620, height: 400 });
    expect([fake.getSetting("stagePadding"), fake.getSetting("itemSizesReference")]).toEqual([0, "positions"]);
    expect(["A", "B"].map((n) => fake.getNodeState(n).isFramed)).toEqual([true, true]);
    // Placement is off: every caption shows on the right
    placeLabels(true);
    flush();
    expect(["A", "B"].map((n) => fake.getNodeState(n).labelSide ?? "auto")).toEqual(["auto", "auto"]);
    // Sizes follow the zoom linearly while framed
    expect((fake.getSetting("zoomToSizeRatioFunction") as (r: number) => number)(0.25)).toBe(0.25);
    frame(null);
    expect([fake.getSetting("stagePadding"), fake.getSetting("itemSizesReference")]).toEqual([30, "screen"]);
    expect(fake.getSetting("zoomToSizeRatioFunction")).toBeUndefined();
    expect(["A", "B"].map((n) => fake.getNodeState(n).isFramed)).toEqual([false, false]);
  });

  it("framed and panned, a swap writes no ring onto the next graph before Sigma has taken it in", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const graph = new MultiDirectedGraph();
    for (const id of ["A", "B"]) graph.addNode(id, { x: 0, y: 0, label: id });
    const { sigma, frame, swap } = createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
    frame({ width: 620, height: 400 });
    flush();
    // A pan or zoom, through the camera's own update
    sigma.getCamera().setState({ x: 0.4, ratio: 0.5 });
    flush();
    const next = new MultiDirectedGraph();
    for (const id of ["A", "B", "C"]) next.addNode(id, { x: 0, y: 0, label: id });
    const writes: string[] = [];
    next.on("eachNodeAttributesUpdated", () => writes.push("during swap"));
    swap(next);
    expect(writes).toEqual([]);
    flush();
    expect(next.getNodeAttribute("C", "ringWidth")).toBeCloseTo(1.5 * Math.min(800 / 620, 600 / 400), 9);
  });

  it("zooming while both rings sit on the floor writes nothing", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const graph = new MultiDirectedGraph();
    for (const id of ["A", "B"]) graph.addNode(id, { x: 0, y: 0, label: id });
    const { sigma, frame } = createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
    // Zoomed far out: 1.5 and 2.2 box units both draw under 1.25 px
    sigma.getCamera().setState({ ratio: 4 });
    frame({ width: 620, height: 400 });
    flush();
    expect([graph.getNodeAttribute("A", "ringWidth"), graph.getNodeAttribute("A", "litRingWidth")]).toEqual([1.25, 1.25]);
    let writes = 0;
    graph.on("eachNodeAttributesUpdated", () => writes++);
    for (const ratio of [4.5, 5, 6]) {
      sigma.getCamera().setState({ ratio });
      flush();
    }
    expect(writes).toBe(0);
  });

  it("framed, the rings are the home page's strokes in box units, at least 1.25 px; unframed, none is written", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const graph = new MultiDirectedGraph();
    for (const id of ["A", "B"]) graph.addNode(id, { x: 0, y: 0, label: id });
    const { sigma, frame } = createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const fake = sigma as unknown as { getDimensions(): { width: number; height: number } };
    // 800 by 600 against 620 by 400: 1.29 px a unit
    frame({ width: 620, height: 400 });
    flush();
    const s = Math.min(800 / 620, 600 / 400);
    expect(graph.getNodeAttribute("A", "ringWidth")).toBeCloseTo(1.5 * s, 9);
    expect(graph.getNodeAttribute("A", "litRingWidth")).toBeCloseTo(2.2 * s, 9);
    // A phone-sized stage: 1.5 units would draw under a pixel
    fake.getDimensions = () => ({ width: 390, height: 600 });
    frame(null);
    flush();
    expect(graph.getNodeAttributes("A")).not.toHaveProperty("ringWidth");
    frame({ width: 620, height: 400 });
    flush();
    expect(graph.getNodeAttribute("A", "ringWidth")).toBe(1.25);
    expect(graph.getNodeAttribute("A", "litRingWidth")).toBeCloseTo((2.2 * 390) / 620, 9);
  });

  it("framed, a relationship is 1 box unit wide and a lit one 2, scaled with the box and zoom; unframed, none is written", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const graph = new MultiDirectedGraph();
    for (const id of ["A", "B"]) graph.addNode(id, { x: 0, y: 0, label: id });
    graph.addEdgeWithKey("ab", "A", "B", { size: 1 });
    const { sigma, frame } = createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const fake = sigma as unknown as { getDimensions(): { width: number; height: number } };
    // A box scale of 2: 1240 by 800 against 620 by 400
    fake.getDimensions = () => ({ width: 1240, height: 800 });
    frame({ width: 620, height: 400 });
    flush();
    expect([graph.getEdgeAttribute("ab", "edgeWidth"), graph.getEdgeAttribute("ab", "litEdgeWidth")]).toEqual([2, 4]);
    // The ring, at the same scale, is twice its 1.5 units
    expect(graph.getNodeAttribute("A", "ringWidth")).toBe(3);
    // Zoomed in twice: twice again
    sigma.getCamera().setState({ ratio: 0.5 });
    flush();
    expect([graph.getEdgeAttribute("ab", "edgeWidth"), graph.getEdgeAttribute("ab", "litEdgeWidth")]).toEqual([4, 8]);
    // Without a box the view draws its own widths (1 and 2 px), and no width is left on the edge
    frame(null);
    flush();
    expect(graph.getEdgeAttributes("ab")).not.toHaveProperty("edgeWidth");
    expect(graph.getEdgeAttributes("ab")).not.toHaveProperty("litEdgeWidth");
    expect(graph.getEdgeAttribute("ab", "size")).toBe(1);
  });

  it("a derived relationship keeps half a plain one's width, framed and unframed, also when it comes after the frame", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const { applyLayers, DERIVED_SIZE } = await import("../../src/graph/layers.js");
    const graph = new MultiDirectedGraph();
    for (const id of ["A", "B", "C"]) graph.addNode(id, { x: 0, y: 0, label: id });
    graph.addEdgeWithKey("ab", "A", "B", { size: 1 });
    const layers = { layer: Int8Array.from([0, -1, 0]), opacity: Float32Array.from([1, 0.25, 1]), derived: Uint32Array.from([0, 2, 1]), hidden: null };
    applyLayers(graph, layers);
    const ac = graph.findEdge((_edge, attrs) => attrs.derived === true)!;
    const { sigma, frame } = createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const fake = sigma as unknown as { getDimensions(): { width: number; height: number } };
    fake.getDimensions = () => ({ width: 1240, height: 800 });
    frame({ width: 620, height: 400 });
    flush();
    expect(graph.getEdgeAttribute(ac, "edgeWidth")).toBe(2 * DERIVED_SIZE);
    // Taken off and added again while framed, as every new look does, with no camera move after
    applyLayers(graph, layers);
    expect([graph.getEdgeAttribute(ac, "edgeWidth"), graph.getEdgeAttribute(ac, "litEdgeWidth")]).toEqual([2 * DERIVED_SIZE, 4]);
    // Unframed: back to its own share of 1 px
    frame(null);
    flush();
    expect(graph.getEdgeAttribute(ac, "edgeWidth")).toBe(DERIVED_SIZE);
    expect(graph.getEdgeAttributes("ab")).not.toHaveProperty("edgeWidth");
  });

  it("a node hovered across a swap stays lit when the next graph has it, and lights nothing when it does not", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const first = new MultiDirectedGraph();
    for (const id of ["A", "B", "C"]) first.addNode(id, { x: 0, y: 0, label: id });
    first.addEdgeWithKey("ab", "A", "B");
    const { sigma, swap } = createRenderer(first, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const fake = sigma as unknown as {
      getNodeState(n: string): Record<string, unknown>;
      handlers: Map<string, (e: { node: string }) => void>;
    };
    swap(first);
    fake.handlers.get("enterNode")!({ node: "A" });
    // The next result keeps A, now joined to D: A's new neighbourhood is lit
    const next = new MultiDirectedGraph();
    for (const id of ["A", "B", "D"]) next.addNode(id, { x: 0, y: 0, label: id });
    next.addEdgeWithKey("ad", "A", "D");
    swap(next);
    expect(["A", "B", "D"].map((n) => fake.getNodeState(n).isDimmed)).toEqual([false, true, false]);
    // A result without A: nothing lit or dimmed
    const without = new MultiDirectedGraph();
    for (const id of ["B", "D"]) without.addNode(id, { x: 0, y: 0, label: id });
    swap(without);
    expect(["B", "D"].map((n) => fake.getNodeState(n).isDimmed)).toEqual([false, false]);
  });

  it("a swap ends a drag under way and starts the label sides from sigma's grid", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const first = new MultiDirectedGraph();
    for (const id of ["A", "B"]) first.addNode(id, { x: 0, y: 0, label: id });
    const { sigma, swap } = createRenderer(first, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const fake = sigma as unknown as {
      internals: { dragManager: { clear: ReturnType<typeof vi.fn> } };
      getNodeState(n: string): Record<string, unknown>;
      setNodeState(n: string, s: Record<string, unknown>): void;
    };
    swap(first);
    // The last graph's placement: A's label hidden, B's on the left
    fake.setNodeState("A", { labelSide: "none" });
    fake.setNodeState("B", { labelSide: "left" });
    const next = new MultiDirectedGraph();
    for (const id of ["A", "B"]) next.addNode(id, { x: 0, y: 0, label: id });
    swap(next);
    expect(fake.internals.dragManager.clear).toHaveBeenCalledTimes(1);
    expect(["A", "B"].map((n) => fake.getNodeState(n).labelSide)).toEqual(["auto", "auto"]);
  });

  it("captions off: every node's label is off, also with the placement on and on a new graph; on again, they are placed", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const first = new MultiDirectedGraph();
    for (const id of ["A", "B"]) first.addNode(id, { x: 0, y: 0, label: id });
    const live = { current: { palette: DARK, captions: false } };
    const { sigma, swap, relabel, placeLabels } = createRenderer(first, document.createElement("div"), "Inter", live);
    const fake = sigma as unknown as { getNodeState(n: string): Record<string, unknown> };
    const sides = (...ids: string[]) => ids.map((n) => fake.getNodeState(n).labelSide ?? "auto");
    swap(first);
    expect(sides("A", "B")).toEqual(["off", "off"]);
    placeLabels(true);
    flush();
    expect(sides("A", "B")).toEqual(["off", "off"]);
    live.current.captions = true;
    relabel();
    flush();
    expect(sides("A", "B")).not.toContain("off");
    live.current.captions = false;
    relabel();
    expect(sides("A", "B")).toEqual(["off", "off"]);
    const next = new MultiDirectedGraph();
    for (const id of ["C", "D"]) next.addNode(id, { x: 0, y: 0, label: id });
    swap(next);
    expect(sides("C", "D")).toEqual(["off", "off"]);
  });

  it("swaps a graph in when Sigma has no edge-group index or drag helper to point at it", async () => {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const first = new MultiDirectedGraph();
    first.addNode("A", { x: 0, y: 0, label: "A" });
    const { sigma, swap } = createRenderer(first, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const fake = sigma as unknown as { edgeGroups?: unknown; internals?: unknown; graph: unknown; refreshes: unknown[] };
    // A later Sigma 4.x that renames its private helpers
    delete fake.edgeGroups;
    delete fake.internals;
    const next = new MultiDirectedGraph();
    next.addNode("B", { x: 0, y: 0, label: "B" });
    expect(() => swap(next)).not.toThrow();
    expect(fake.graph).toBe(next);
    expect(fake.refreshes.at(-1)).toEqual({ schedule: true });
  });
});

describe("the 2.5D lower layer", () => {
  /** a - x - b with x on the lower layer, and c on its own. */
  async function lowered() {
    const { createRenderer } = await import("../../src/graph/renderer.js");
    const { applyLayers } = await import("../../src/graph/layers.js");
    const graph = new MultiDirectedGraph();
    for (const id of ["a", "x", "b", "c"]) graph.addNode(id, { x: 0, y: 0, label: id });
    graph.addEdgeWithKey("ax", "a", "x");
    graph.addEdgeWithKey("xb", "x", "b");
    applyLayers(graph, {
      layer: Int8Array.from([0, -1, 0, 0]),
      opacity: Float32Array.from([1, 0.25, 1, 1]),
      derived: Uint32Array.from([0, 2, 1]),
      hidden: { kind: "node", type: "City", score: 1, candidates: [] },
    });
    const renderer = createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
    const sigma = renderer.sigma as unknown as {
      getNodeState(n: string): Record<string, unknown>;
      edgeStates: Map<string, Record<string, unknown>>;
      handlers: Map<string, (event: { node: string }) => void>;
    };
    return { renderer, sigma };
  }

  it("a selection raises its lower-layer neighbours and the relationships to them, and lets them go again", async () => {
    const { renderer, sigma } = await lowered();
    renderer.select("a");
    expect(sigma.getNodeState("x").isRaised).toBe(true);
    expect(sigma.edgeStates.get("ax")?.isRaised).toBe(true);
    expect(sigma.edgeStates.get("xb")?.isRaised).toBe(false);
    expect(sigma.getNodeState("c").isRaised).toBe(false);
    renderer.select(null);
    expect(sigma.getNodeState("x").isRaised).toBe(false);
    expect(sigma.edgeStates.get("ax")?.isRaised).toBe(false);
  });

  it("the pointer passes over a lowered node: it lights nothing", async () => {
    const { sigma } = await lowered();
    sigma.handlers.get("enterNode")!({ node: "x" });
    expect(["a", "b", "c"].map((n) => sigma.getNodeState(n).isDimmed ?? false)).toEqual([false, false, false]);
    // An upper-layer node's hover lights its neighbourhood as before
    sigma.handlers.get("enterNode")!({ node: "c" });
    expect(sigma.getNodeState("a").isDimmed).toBe(true);
  });
});
