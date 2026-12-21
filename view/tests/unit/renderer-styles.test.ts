import { describe, expect, it, vi } from "vitest";
import { applyStyles, buildGraph, CategoryRegistry, countBy, mixOver, nodeSize, paintGraph, PRESETS, type GraphData } from "../../src/index.js";
import { DIM } from "../../src/graph/model.js";
import { drawnSize, NODE_SHAPES, slotShape } from "../../src/graph/shapes.js";
import { DARK, LIGHT } from "../../src/theme/palette.js";

// sigma/types reads WebGL constants as it loads; jsdom has none, so any constant reads as 0
vi.hoisted(() => {
  const constants = new Proxy({}, { get: () => 0 });
  Object.assign(globalThis, { WebGLRenderingContext: constants, WebGL2RenderingContext: constants });
});
const { analyzeStyleDeclaration, evaluateEdgeStyle, evaluateNodeStyle } = await import("sigma/types");

// jsdom has no WebGL: the mocked Sigma keeps the options the renderer gives it, styles included
const made: { styles: { nodes: object; edges: object }; settings: Record<string, unknown>; primitives: { nodes: { shapes: { name: string }[] } } }[] = [];
vi.mock("@sigma/node-border", () => ({ layerBorder: () => ({}) }));
vi.mock("sigma/rendering", () => ({
  extremityArrow: () => ({}),
  layerPlain: () => ({ plain: true }),
  pathCurved: () => ({}),
  pathLine: () => ({}),
  pathLoop: () => ({}),
  sdfCircle: () => ({ name: "circle" }),
  sdfSquare: () => ({ name: "square" }),
  sdfTriangle: () => ({ name: "triangle" }),
  sdfDiamond: () => ({ name: "diamond" }),
}));
vi.mock("sigma", () => ({
  default: class {
    constructor(_graph: unknown, _container: unknown, options: (typeof made)[number]) {
      made.push(options);
    }
    on() {}
    getCamera() {
      return { on() {}, removeListener() {} };
    }
    setNodeState() {}
    setEdgeState() {}
    getSetting() {
      return undefined;
    }
    setSetting() {}
  },
}));

const sample: GraphData = {
  nodes: [
    { id: "a", labels: ["Person"], properties: { name: "Richard" } },
    { id: "b", labels: ["Company"], properties: { name: "Hooli" } },
  ],
  edges: [{ id: "e", type: "WORKS_AT", source: "a", target: "b", properties: {} }],
};

async function setup() {
  const { createRenderer } = await import("../../src/graph/renderer.js");
  const graph = buildGraph(sample);
  const registry = new CategoryRegistry();
  registry.assign(countBy(graph.nodes(), (id) => graph.getNodeAttribute(id, "category") ?? undefined));
  // As the view's repaint does: sizes and captions, then colours
  applyStyles(graph, sample, {});
  paintGraph(graph, registry, DARK);
  createRenderer(graph, document.createElement("div"), "Inter", { current: { palette: DARK } });
  return { graph, registry, styles: made[made.length - 1].styles };
}

/** Every function in a style declaration, however deep. */
function functionsIn(value: unknown): number {
  if (typeof value === "function") return 1;
  if (typeof value !== "object" || value === null) return 0;
  return Object.values(value).reduce((sum: number, v) => sum + functionsIn(v), 0);
}

const nodeState = (state: Record<string, unknown> = {}) => ({
  isHovered: false,
  isHidden: false,
  isHighlighted: false,
  isDragged: false,
  isSelected: false,
  isCursor: false,
  isDimmed: false,
  labelSide: "auto",
  ...state,
});
const edgeState = (state: Record<string, unknown> = {}) => ({ isHovered: false, isHidden: false, isLit: false, isDimmed: false, ...state });

describe("renderer motion", () => {
  it("under reduced motion the camera neither eases a zoom, glides after a drag, nor animates a double-click zoom", async () => {
    vi.stubGlobal("matchMedia", (query: string) => ({ matches: query.includes("reduce"), addEventListener() {}, removeEventListener() {} }));
    try {
      await setup();
      expect(made[made.length - 1].settings).toMatchObject({ zoomDuration: 0, inertiaDuration: 0, doubleClickZoomingDuration: 0 });
    } finally {
      vi.unstubAllGlobals();
    }
  });
});

describe("renderer styles", () => {
  it("a camera-only update does not re-style every element", async () => {
    const { styles } = await setup();
    // Sigma re-styles every node and edge on a graph-state change (a zoom starting or ending) only for styles that
    // may read graph state, which includes every function. State conditionals over attributes refresh only the
    // elements whose own state changed.
    expect(functionsIn(styles.nodes)).toBe(0);
    expect(functionsIn(styles.edges)).toBe(0);
    expect(analyzeStyleDeclaration(styles.nodes as never).dependency).toBe("item-state");
    expect(analyzeStyleDeclaration(styles.edges as never).dependency).toBe("item-state");
  });

  it("puts a framed caption on a backing in the stage colour, and an unframed one on none", async () => {
    const { graph, styles } = await setup();
    const node = (state: Record<string, unknown>) =>
      evaluateNodeStyle(styles.nodes as never, graph.getNodeAttributes("a"), nodeState(state) as never, {} as never, graph);
    expect(node({ isFramed: true })).toMatchObject({ labelBackgroundColor: DARK.background, labelBackgroundPadding: 1 });
    expect(node({}).labelBackgroundColor).toBeUndefined();
    // Faded outside a match: no backing, so the match's relationships behind it show
    expect(node({ isFramed: true, isFaded: true }).labelBackgroundColor).toBe("rgba(0, 0, 0, 0)");
    // On the surface stage the backing is the surface
    paintGraph(graph, new CategoryRegistry(), DARK, { stage: "surface" });
    expect(node({ isFramed: true }).labelBackgroundColor).toBe(DARK.surface);
  });

  it("draws each node state in the colours it had", async () => {
    const { graph, registry, styles } = await setup();
    const ring = registry.colorFor(graph.getNodeAttribute("a", "category"), DARK);
    const fill = mixOver(ring, DARK.background, 0.38);
    const node = (state: Record<string, unknown>) =>
      evaluateNodeStyle(styles.nodes as never, graph.getNodeAttributes("a"), nodeState(state) as never, {} as never, graph);
    expect(node({})).toMatchObject({
      borderColor: ring,
      fillColor: fill,
      labelColor: DARK.label,
      labelVisibility: "auto",
      labelPosition: "right",
      depth: "nodes",
    });
    expect(node({ isSelected: true })).toMatchObject({ borderColor: DARK.selection, fillColor: fill, labelVisibility: "visible", depth: "topNodes" });
    expect(node({ isDimmed: true })).toMatchObject({
      borderColor: mixOver(ring, DARK.background, DIM),
      fillColor: mixOver(fill, DARK.background, DIM),
      labelColor: mixOver(DARK.label, DARK.background, DIM),
    });
    expect(node({ isHovered: true, labelSide: "none" })).toMatchObject({ labelVisibility: "visible", depth: "topNodes" });
    // The keyboard cursor has a mark of its own: its ring in the highlight colour, also on a selected node
    expect(node({ isCursor: true, labelSide: "none" })).toMatchObject({
      borderColor: DARK.highlight,
      labelVisibility: "visible",
      depth: "topNodes",
    });
    expect(DARK.highlight).not.toBe(ring);
    expect(node({ isCursor: true, isSelected: true })).toMatchObject({ borderColor: DARK.highlight });
    expect(node({ labelSide: "none" })).toMatchObject({ labelVisibility: "hidden" });
    expect(node({ labelSide: "left" })).toMatchObject({ labelVisibility: "visible", labelPosition: "left" });
    expect(node({ isHidden: true })).toMatchObject({ visibility: "hidden" });
    // Captions off: hidden, framed or not, but the hovered, selected and cursor node keep theirs
    expect(node({ labelSide: "off" })).toMatchObject({ labelVisibility: "hidden" });
    expect(node({ labelSide: "off", isFramed: true })).toMatchObject({ labelVisibility: "hidden" });
    for (const state of ["isHovered", "isSelected", "isCursor"])
      expect(node({ labelSide: "off", [state]: true })).toMatchObject({ labelVisibility: "visible" });
    // With them on, a framed box shows every caption, one placement hid too
    expect(node({ labelSide: "none", isFramed: true })).toMatchObject({ labelVisibility: "visible" });
  });

  it("draws each node in its label's shape, a circle by default, with Sigma's own shape programs", async () => {
    const { graph, styles } = await setup();
    const shape = () => evaluateNodeStyle(styles.nodes as never, graph.getNodeAttributes("a"), nodeState() as never, {} as never, graph).shape;
    expect(shape()).toBe("circle");
    applyStyles(graph, sample, { Person: { shape: "diamond" } });
    expect(shape()).toBe("diamond");
    expect(made[made.length - 1].primitives.nodes.shapes.map((s) => s.name)).toEqual([...NODE_SHAPES]);
    // The names Sigma registers its shapes under are the style's values
    const real = await vi.importActual<typeof import("sigma/rendering")>("sigma/rendering");
    expect([real.sdfCircle(), real.sdfSquare(), real.sdfTriangle(), real.sdfDiamond()].map((s) => s.name)).toEqual([...NODE_SHAPES]);
  });

  it("draws print's categories in four shapes, two shades each, where a label style's shape still wins", async () => {
    const { graph, styles } = await setup();
    const shape = () => evaluateNodeStyle(styles.nodes as never, graph.getNodeAttributes("a"), nodeState() as never, {} as never, graph).shape;
    const shapes = PRESETS.print.shapes;
    // a is a Person, given the third slot here: print's triangle
    applyStyles(graph, sample, {}, undefined, (category) => slotShape(shapes, category === "Person" ? 2 : null));
    expect(shape()).toBe("triangle");
    expect(graph.getNodeAttribute("a", "size")).toBeCloseTo(drawnSize("triangle", nodeSize(graph.degree("a"))), 9);
    applyStyles(graph, sample, { Person: { shape: "square" } }, undefined, (category) => slotShape(shapes, category === "Person" ? 2 : null));
    expect(shape()).toBe("square");
  });

  it("draws the cursor node larger than it is otherwise, also when it is selected", async () => {
    const { graph, styles } = await setup();
    const size = (state: Record<string, unknown>) =>
      evaluateNodeStyle(styles.nodes as never, graph.getNodeAttributes("a"), nodeState(state) as never, {} as never, graph).size as number;
    expect(size({ isCursor: true })).toBeGreaterThan(size({}));
    expect(size({ isCursor: true, isSelected: true })).toBeGreaterThan(size({ isSelected: true }));
    // The node's own size is untouched: the layout and the other nodes never see the cursor
    expect(size({})).toBe(graph.getNodeAttribute("a", "size"));
  });

  it("a relationship shows a pointer, as a node does, where it can be picked", async () => {
    const { graph, styles } = await setup();
    const edge = evaluateEdgeStyle(styles.edges as never, graph.getEdgeAttributes("e"), edgeState({}) as never, {} as never, graph);
    expect(edge).toMatchObject({ cursor: "pointer" });
  });

  it("draws each edge state in the colours it had, also after a theme switch", async () => {
    const { graph, registry, styles } = await setup();
    const edge = (state: Record<string, unknown>) =>
      evaluateEdgeStyle(styles.edges as never, graph.getEdgeAttributes("e"), edgeState(state) as never, {} as never, graph);
    expect(edge({})).toMatchObject({ color: DARK.edge, depth: "edges" });
    expect(edge({ isLit: true })).toMatchObject({ color: DARK.highlight, depth: "topEdges" });
    expect(edge({ isDimmed: true })).toMatchObject({ color: mixOver(DARK.edge, DARK.background, DIM) });
    paintGraph(graph, registry, LIGHT);
    expect(edge({ isDimmed: true })).toMatchObject({ color: mixOver(LIGHT.edge, LIGHT.background, DIM) });
    expect(edge({ isLit: true })).toMatchObject({ color: LIGHT.highlight });
  });

  it("the home look: a surface stage, per-type edge tones and no arrowheads; the defaults draw as before", async () => {
    const { graph, registry, styles } = await setup();
    const node = () => evaluateNodeStyle(styles.nodes as never, graph.getNodeAttributes("a"), nodeState() as never, {} as never, graph);
    const edge = () => evaluateEdgeStyle(styles.edges as never, graph.getEdgeAttributes("e"), edgeState() as never, {} as never, graph);
    const ring = registry.colorFor(graph.getNodeAttribute("a", "category"), DARK);
    expect(node()).toMatchObject({ fillColor: mixOver(ring, DARK.background, 0.38) });
    expect(edge()).toMatchObject({ color: DARK.edge, head: "arrow" });
    paintGraph(graph, registry, DARK, { stage: "surface", edgeTone: (type) => (type === "KNOWS" ? "input" : "edge-strong"), arrows: false });
    expect(node()).toMatchObject({ fillColor: mixOver(ring, DARK.surface, 0.38) });
    expect(edge()).toMatchObject({ color: DARK.strongEdge, head: "none" });
    expect(DARK.strongEdge).not.toBe(DARK.edge);
  });

  it("the old faint tone, border-strong, now draws as input: at least 3:1, as every edge is", async () => {
    const { graph, registry, styles } = await setup();
    const edge = () => evaluateEdgeStyle(styles.edges as never, graph.getEdgeAttributes("e"), edgeState() as never, {} as never, graph);
    paintGraph(graph, registry, DARK, { edgeTone: () => "border-strong" });
    expect(edge()).toMatchObject({ color: DARK.edge });
  });

  it("a match: its nodes and edges stay, its edges 2px in the lit tone, its labels in the foreground; the rest fades to 0.18", async () => {
    const { graph, registry, styles } = await setup();
    const node = (state: Record<string, unknown>) =>
      evaluateNodeStyle(styles.nodes as never, graph.getNodeAttributes("a"), nodeState(state) as never, {} as never, graph);
    const edge = (state: Record<string, unknown>) =>
      evaluateEdgeStyle(styles.edges as never, graph.getEdgeAttributes("e"), edgeState(state) as never, {} as never, graph);
    expect(node({ isMatched: true })).toMatchObject({ labelColor: DARK.selection, opacity: 1 });
    expect(node({ isFaded: true })).toMatchObject({ opacity: 0.18, labelColor: mixOver(DARK.label, DARK.background, 0.18) });
    expect(node({})).toMatchObject({ opacity: 1 });
    expect(edge({ isMatched: true })).toMatchObject({ color: DARK.highlight, size: 2, depth: "topEdges", opacity: 1 });
    expect(edge({ isFaded: true })).toMatchObject({ opacity: 0.18, size: 1 });
    paintGraph(graph, registry, DARK, { litTone: "spark" });
    expect(edge({ isMatched: true })).toMatchObject({ color: DARK.spark });
  });

  it("the keyboard cursor and the selection never fade with a match, mark, ring and caption alike", async () => {
    const { graph, styles } = await setup();
    const node = (state: Record<string, unknown>) =>
      evaluateNodeStyle(styles.nodes as never, graph.getNodeAttributes("a"), nodeState(state) as never, {} as never, graph);
    expect(node({ isFaded: true, isCursor: true })).toMatchObject({ opacity: 1, labelColor: DARK.label, borderColor: DARK.highlight });
    expect(node({ isFaded: true, isSelected: true })).toMatchObject({ opacity: 1, labelColor: DARK.label, borderColor: DARK.selection });
  });

  it("without a match the caption order is 0.3.0's: a selected node the search dims has a dimmed caption", async () => {
    const { graph, styles } = await setup();
    const node = (state: Record<string, unknown>) =>
      evaluateNodeStyle(styles.nodes as never, graph.getNodeAttributes("a"), nodeState(state) as never, {} as never, graph);
    expect(node({ isSelected: true, isDimmed: true }).labelColor).toBe(mixOver(DARK.label, DARK.background, DIM));
    // A selected node in a match keeps its caption in the foreground
    expect(node({ isSelected: true, isMatched: true }).labelColor).toBe(DARK.selection);
  });

  it("a framed caption is 11 box units, never under 11 screen pixels, and follows the zoom", async () => {
    const { framedLabelRatio } = await import("../../src/graph/renderer.js");
    // Sigma draws the caption at its label size divided by the ratio; the label size framed is 11 x 6 / 3.25 (the gap
    // past a ring centred on r, which is the home page's 4 units past r)
    const caption = (ratio: number, scale: number) => (11 * 6) / 3.25 / framedLabelRatio(ratio, scale);
    // 1,440 wide: 2.14 px a unit
    expect(caption(1, 2.14)).toBeCloseTo(11 * 2.14, 9);
    expect(caption(0.5, 2.14)).toBeCloseTo(2 * 11 * 2.14, 9);
    // 390 wide: 0.63 px a unit would draw 7 px; the floor holds it at 11
    expect(caption(1, 390 / 620)).toBeCloseTo(11, 9);
    // Zoomed in far enough, the box units take over again
    expect(caption(0.25, 390 / 620)).toBeCloseTo((11 * 390) / 620 / 0.25, 9);
  });

  it("framed, a node is drawn at its framed size (lit when matched), so its ring is centred on its edge; unframed at its size", async () => {
    const { graph, styles } = await setup();
    const size = (state: Record<string, unknown>) =>
      evaluateNodeStyle(styles.nodes as never, graph.getNodeAttributes("a"), nodeState(state) as never, {} as never, graph).size;
    const attrs = graph.getNodeAttributes("a");
    expect(size({ isFramed: true })).toBe(attrs.framedSize);
    expect(size({ isFramed: true, isMatched: true })).toBe(attrs.framedLitSize);
    expect(size({})).toBe(attrs.size);
    expect(attrs.framedSize).toBe(attrs.size + 0.75);
  });

  it("a matched node that the search dims has a dimmed caption too", async () => {
    const { graph, styles } = await setup();
    const node = (state: Record<string, unknown>) =>
      evaluateNodeStyle(styles.nodes as never, graph.getNodeAttributes("a"), nodeState(state) as never, {} as never, graph);
    expect(node({ isMatched: true, isDimmed: true }).labelColor).toBe(mixOver(DARK.label, DARK.background, DIM));
  });
});

describe("the 2.5D lower layer's styles", () => {
  it("draws the lower layer first, in its own depth layers, faint until raised; every relationship solid", async () => {
    const { graph, styles } = await setup();
    const options = made[made.length - 1] as unknown as {
      primitives: { depthLayers: string[]; edges: { layers: { plain?: boolean }[] } };
    };
    expect(options.primitives.depthLayers).toEqual(["backgroundEdges", "backgroundNodes", "edges", "topEdges", "nodes", "topNodes"]);
    // One solid line per relationship: a derived one (2.5D) is thinner and lighter, not dashed
    expect(options.primitives.edges.layers).toEqual([{ plain: true }]);
    graph.mergeNodeAttributes("a", { background: true, layerOpacity: 0.25 });
    graph.mergeEdgeAttributes("e", { background: true, layerOpacity: 0.25 });
    const node = (state: Record<string, unknown>) =>
      evaluateNodeStyle(styles.nodes as never, graph.getNodeAttributes("a"), nodeState(state) as never, {} as never, graph);
    const edge = (state: Record<string, unknown>) =>
      evaluateEdgeStyle(styles.edges as never, graph.getEdgeAttributes("e"), edgeState(state) as never, {} as never, graph);
    expect(node({})).toMatchObject({ opacity: 0.25, depth: "backgroundNodes", labelColor: graph.getNodeAttribute("a", "fadeLabelColor") });
    expect(node({ isRaised: true })).toMatchObject({ opacity: 1, depth: "nodes", labelColor: graph.getNodeAttribute("a", "labelColor") });
    expect(edge({})).toMatchObject({ opacity: 0.25, depth: "backgroundEdges" });
    expect(edge({ isRaised: true })).toMatchObject({ opacity: 1, depth: "edges" });
    // The upper layer draws as before
    graph.removeNodeAttribute("a", "background");
    expect(node({})).toMatchObject({ opacity: 1, depth: "nodes" });
  });
});
