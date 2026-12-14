import { MultiDirectedGraph } from "graphology";
import { describe, expect, it } from "vitest";
import { derivedEdgeOf } from "../../src/index.js";
import { applyLayers, clearLayers, DERIVED_SIZE, inkAlphaOf, raisedOf, type LayerData } from "../../src/graph/layers.js";

// a - x - b, with c joined to a: x is a City, put on the lower layer, and a-x-b becomes a derived a-b through x
function graph(): MultiDirectedGraph {
  const g = new MultiDirectedGraph();
  for (const id of ["a", "x", "b", "c"]) g.addNode(id, { x: 0, y: 0 });
  g.addEdgeWithKey("ax", "a", "x");
  g.addEdgeWithKey("xb", "x", "b");
  g.addEdgeWithKey("ac", "a", "c");
  return g;
}

const lowerX = (extra: Partial<LayerData> = {}): LayerData => ({
  layer: Int8Array.from([0, -1, 0, 0]),
  opacity: Float32Array.from([1, 0.3, 1, 1]),
  derived: Uint32Array.from([0, 2, 1]),
  hidden: { kind: "node", type: "City", score: 2, candidates: [] },
  ...extra,
});

describe("the 2.5D layers in the graph model", () => {
  it("puts the lower layer's nodes and their relationships in the background, at kosmeo's opacity", () => {
    const g = graph();
    applyLayers(g, lowerX());
    expect(g.filterNodes((_id, a) => a.background === true)).toEqual(["x"]);
    expect(g.getNodeAttribute("x", "layerOpacity")).toBeCloseTo(0.3);
    // An edge without a layer of its own sits on the lower of its ends
    expect(g.filterEdges((_e, a) => a.background === true).sort()).toEqual(["ax", "xb"]);
    expect(g.getEdgeAttribute("ac", "background")).toBeUndefined();
  });

  it("takes an edge's own layer when kosmeo gives one: a hidden relationship type", () => {
    const g = graph();
    applyLayers(g, lowerX({ layer: Int8Array.from([0, 0, 0, 0]), derived: new Uint32Array(), edgeLayer: Int8Array.from([0, 0, -1]) }));
    expect(g.filterEdges((_e, a) => a.background === true)).toEqual(["ac"]);
    expect(g.filterNodes((_id, a) => a.background === true)).toEqual([]);
  });

  it("adds each derived relationship once, solid and thin, with no arrowhead, naming the node it goes through", () => {
    const g = graph();
    applyLayers(g, lowerX({ derived: Uint32Array.from([0, 2, 1, 0, 2, 1]) }));
    const derived = g.filterEdges((_e, a) => a.derived === true);
    expect(derived).toHaveLength(1);
    expect(g.extremities(derived[0])).toEqual(["a", "b"]);
    expect(g.getEdgeAttributes(derived[0])).toMatchObject({ via: "x", edgeWidth: DERIVED_SIZE, head: "none" });
    expect(g.getEdgeAttribute(derived[0], "dashGap")).toBeUndefined();
    // a plain relationship is size 1 (model.ts)
    expect(DERIVED_SIZE).toBeLessThan(1);
    expect(derivedEdgeOf(g, derived[0])).toEqual({ source: "a", target: "b", via: "x" });
    expect(derivedEdgeOf(g, "ax")).toBeNull();
    expect(derivedEdgeOf(g, "nope")).toBeNull();
  });

  it("inks a new derived relationship at once, at half the alpha the edges are drawn at", () => {
    // The density pass already gave the plain edges their alpha: a derived one doesn't flash at 1 until the next pass
    const g = graph();
    g.updateEachEdgeAttributes((_e, a) => ({ ...a, inkAlpha: 0.6 }));
    applyLayers(g, lowerX());
    const [derived] = g.filterEdges((_e, a) => a.derived === true);
    expect(g.getEdgeAttribute(derived, "inkAlpha")).toBeCloseTo(0.3);
    // Alpha 0 is an alpha: the derived one stays unseen too
    const unseen = graph();
    unseen.updateEachEdgeAttributes((_e, a) => ({ ...a, inkAlpha: 0 }));
    applyLayers(unseen, lowerX());
    expect(unseen.getEdgeAttribute(unseen.filterEdges((_e, a) => a.derived === true)[0], "inkAlpha")).toBe(0);
    // Before any density pass it waits for that pass, as every edge does
    const fresh = graph();
    applyLayers(fresh, lowerX());
    expect(fresh.getEdgeAttribute(fresh.filterEdges((_e, a) => a.derived === true)[0], "inkAlpha")).toBeUndefined();
  });

  it("adds a derived relationship whose key a result's own edge already has", () => {
    const g = graph();
    g.addEdgeWithKey("derived:a>b~x", "a", "c");
    applyLayers(g, lowerX());
    const derived = g.filterEdges((_e, a) => a.derived === true);
    expect(derived).toHaveLength(1);
    expect(g.extremities(derived[0])).toEqual(["a", "b"]);
    expect(g.getEdgeAttribute("derived:a>b~x", "derived")).toBeUndefined();
  });

  it("applied again or cleared, leaves no trace of the layers before", () => {
    const g = graph();
    applyLayers(g, lowerX());
    applyLayers(g, lowerX());
    expect(g.size).toBe(4);
    clearLayers(g);
    expect(g.size).toBe(3);
    expect(g.filterNodes((_id, a) => "background" in a || "layerOpacity" in a)).toEqual([]);
    expect(g.filterEdges((_e, a) => "background" in a)).toEqual([]);
  });

  it("a selection raises its lower-layer neighbours and the relationships to them; a selected background node itself", () => {
    const g = graph();
    applyLayers(g, lowerX());
    expect(raisedOf(g, ["a"])).toEqual({ nodes: new Set(["x"]), edges: new Set(["ax"]) });
    expect(raisedOf(g, ["c"])).toEqual({ nodes: new Set(), edges: new Set() });
    expect(raisedOf(g, ["x"]).nodes).toEqual(new Set(["x"]));
    expect(raisedOf(g, ["gone"])).toEqual({ nodes: new Set(), edges: new Set() });
    // A selected relationship: one on the lower layer is raised, one on top is not
    expect(raisedOf(g, ["xb"])).toEqual({ nodes: new Set(), edges: new Set(["xb"]) });
    expect(raisedOf(g, ["ac"])).toEqual({ nodes: new Set(), edges: new Set() });
  });
});

describe("a derived relationship's alpha", () => {
  it("is half the density's, so it reads lighter than the edges it runs beside", () => {
    expect(inkAlphaOf({ derived: true }, 0.6)).toBeCloseTo(0.3);
    expect(inkAlphaOf({}, 0.6)).toBe(0.6);
  });
});
