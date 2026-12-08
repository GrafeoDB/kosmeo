import { describe, expect, it } from "vitest";
import {
  buildGraph,
  CategoryRegistry,
  categoryOf,
  countBy,
  displayName,
  legendEntries,
  contrast,
  mixOver,
  nodeSize,
  paintGraph,
  seedPosition,
  type GraphData,
  type GraphEdge,
  type GraphNode,
} from "../../src/index.js";
import { DIM, EDGE_TINT, tintsEdges } from "../../src/graph/model.js";
import { DARK, LIGHT } from "../../src/theme/palette.js";

const node = (id: string, labels: string[] = [], properties: Record<string, unknown> = {}): GraphNode => ({ id, labels, properties });
const edge = (id: string, source: string, target: string, type = "KNOWS"): GraphEdge => ({ id, type, source, target, properties: {} });
const result = (nodes: GraphNode[], edges: GraphEdge[] = []): GraphData => ({ nodes, edges });

function registryFor(graph: ReturnType<typeof buildGraph>) {
  const r = new CategoryRegistry();
  r.assign(countBy(graph.nodes(), (id) => graph.getNodeAttribute(id, "category") ?? undefined));
  return r;
}

describe("result helpers", () => {
  it("displayName takes name, title, label, else the id", () => {
    expect(displayName(node("1", [], { name: "Ada", title: "T" }))).toBe("Ada");
    expect(displayName(node("1", [], { name: "", title: "T" }))).toBe("T");
    expect(displayName(node("1", [], { label: "L" }))).toBe("L");
    expect(displayName(node("1", [], { name: 5 }))).toBe("1");
  });

  it("displayName shortens an http(s) IRI id to its local name, and keeps any other id whole", () => {
    const iri = "https://docs.grafeo.dev/datasets/silicon-valley/id#invested-in-russ-hanneman-pied-piper-1";
    expect(displayName(node(iri))).toBe("invested-in-russ-hanneman-pied-piper-1");
    expect(displayName(node("http://example.org/people/ada"))).toBe("ada");
    expect(displayName(node(iri, [], { name: "Russ" }))).toBe("Russ");
    // The query is not the name, and a fragment is taken whole
    expect(displayName(node("https://example.org/people/ada?view=/compact"))).toBe("ada");
    expect(displayName(node("https://example.org/people/ada?view=1#me/home"))).toBe("me/home");
    expect(displayName(node("https://example.org/people/Zoë"))).toBe("Zoë");
    // No fragment and nothing after the path's last /: the whole IRI
    expect(displayName(node("https://example.org/people/"))).toBe("https://example.org/people/");
    expect(displayName(node("https://example.org?q=a/b"))).toBe("https://example.org?q=a/b");
    // Not an http(s) IRI: as it is
    expect(displayName(node("urn:isbn:0451450523"))).toBe("urn:isbn:0451450523");
    expect(displayName(node("a/b#c"))).toBe("a/b#c");
  });

  it("categoryOf is the first label or null", () => {
    expect(categoryOf(node("1", ["P", "Q"]))).toBe("P");
    expect(categoryOf(node("1"))).toBeNull();
  });
});

describe("buildGraph", () => {
  it("one node per repeated id", () => {
    const a = node("a", ["P"]);
    const g = buildGraph(result([a, a, a]));
    expect(g.order).toBe(1);
  });

  it("dangling edges are skipped", () => {
    let g!: ReturnType<typeof buildGraph>;
    expect(() => {
      g = buildGraph(result([node("a")], [edge("e", "a", "zzz"), edge("f", "zzz", "a")]));
    }).not.toThrow();
    expect(g.size).toBe(0);
  });

  it("parallel edges and self-loops are kept", () => {
    const g = buildGraph(result([node("a"), node("b")], [edge("e1", "a", "b"), edge("e2", "a", "b", "LIKES"), edge("e3", "a", "a")]));
    expect(g.size).toBe(3);
    expect(g.getEdgeAttribute("e2", "relType")).toBe("LIKES");
    expect(g.getEdgeAttribute("e2", "type")).toBe("arrow");
    expect(g.getEdgeAttribute("e2", "size")).toBe(1);
  });

  it("a repeated edge id is added once", () => {
    const g = buildGraph(result([node("a"), node("b")], [edge("e", "a", "b"), edge("e", "a", "b")]));
    expect(g.size).toBe(1);
  });

  it("sets label, category, size and position on nodes", () => {
    const g = buildGraph(result([node("a", ["P"], { name: "Ada" }), node("b")], [edge("e", "a", "b")]));
    expect(g.getNodeAttribute("a", "label")).toBe("Ada");
    expect(g.getNodeAttribute("a", "category")).toBe("P");
    expect(g.getNodeAttribute("b", "category")).toBeNull();
    expect(g.getNodeAttribute("a", "size")).toBe(nodeSize(1));
    expect(g.getNodeAttribute("b", "x")).toBe(seedPosition(1).x);
  });

  it("size grows with degree and is capped", () => {
    expect(nodeSize(0)).toBe(5);
    expect(nodeSize(4)).toBeGreaterThan(nodeSize(1));
    expect(nodeSize(1000)).toBe(14);
  });

  it("seed positions are deterministic", () => {
    expect(seedPosition(0)).toEqual({ x: 0, y: 0 });
    expect(seedPosition(5)).toEqual(seedPosition(5));
    const p = seedPosition(4);
    expect(p.x).toBeCloseTo(20 * Math.cos(4 * 2.39996));
    expect(p.y).toBeCloseTo(20 * Math.sin(4 * 2.39996));
    const a = buildGraph(result([node("a"), node("b")]));
    const b = buildGraph(result([node("a"), node("b")]));
    expect(a.getNodeAttributes("b")).toEqual(b.getNodeAttributes("b"));
  });
});

describe("paintGraph", () => {
  const sample = () => buildGraph(result([node("a", ["P"]), node("b", ["Q"]), node("c")], [edge("e", "a", "b")]));

  it("leaves positions alone", () => {
    const g = sample();
    const reg = registryFor(g);
    const before = g.mapNodes((_id, at) => [at.x, at.y, at.size]);
    paintGraph(g, reg, DARK);
    const dark = g.getNodeAttribute("a", "fillColor");
    paintGraph(g, reg, LIGHT);
    expect(g.mapNodes((_id, at) => [at.x, at.y, at.size])).toEqual(before);
    expect(g.getNodeAttribute("a", "fillColor")).not.toBe(dark);
  });

  it("fill is the colour at 38% over the background", () => {
    const g = sample();
    const reg = registryFor(g);
    paintGraph(g, reg, DARK);
    const cat = g.getNodeAttribute("a", "category");
    const ring = reg.colorFor(cat, DARK);
    expect(g.getNodeAttribute("a", "color")).toBe(ring);
    expect(g.getNodeAttribute("a", "borderColor")).toBe(ring);
    expect(g.getNodeAttribute("a", "fillColor")).toBe(mixOver(ring, DARK.background, 0.38));
    expect(g.getNodeAttribute("c", "color")).toBe(DARK.other);
    expect(g.getEdgeAttribute("e", "color")).toBe(DARK.edge);
  });

  it("the keyboard cursor ring is the highlight colour, which in dark stands apart from every node ring", () => {
    const g = sample();
    const reg = registryFor(g);
    for (const palette of [DARK, LIGHT]) {
      paintGraph(g, reg, palette);
      expect(g.getNodeAttribute("a", "cursorColor")).toBe(palette.highlight);
    }
    const nearest = (colour: string) => Math.min(...[...DARK.data, DARK.other].map((ring) => contrast(colour, ring)));
    // The ring token came within 1.01 of a data ring in dark; the highlight keeps 1.4 from the nearest
    expect(nearest(DARK.highlight)).toBeGreaterThanOrEqual(1.4);
  });

  it("tints an edge inside a category, half into the grey; an edge between categories stays grey", () => {
    const g = buildGraph(result([node("a", ["P"]), node("b", ["P"]), node("c", ["Q"])], [edge("in", "a", "b"), edge("across", "b", "c")]));
    const reg = registryFor(g);
    paintGraph(g, reg, DARK);
    const ring = reg.colorFor("P", DARK);
    expect(g.getEdgeAttribute("in", "color")).toBe(mixOver(ring, DARK.edge, EDGE_TINT));
    expect(g.getEdgeAttribute("in", "dimColor")).toBe(mixOver(mixOver(ring, DARK.edge, EDGE_TINT), DARK.background, DIM));
    expect(g.getEdgeAttribute("across", "color")).toBe(DARK.edge);
    expect(g.getEdgeAttribute("in", "litColor")).toBe(DARK.highlight);
    paintGraph(g, reg, DARK, { edgeTint: "off" });
    expect(g.getEdgeAttribute("in", "color")).toBe(DARK.edge);
  });

  it("leaves the edges grey on auto when every node has one category", () => {
    const g = buildGraph(result([node("a", ["P"]), node("b", ["P"])], [edge("in", "a", "b")]));
    paintGraph(g, registryFor(g), DARK);
    expect(tintsEdges(g, {})).toBe(false);
    expect(g.getEdgeAttribute("in", "color")).toBe(DARK.edge);
  });
});

describe("legendEntries", () => {
  it("lists slots, then Other with the summed count", () => {
    const nodes: GraphNode[] = [];
    for (let i = 0; i < 10; i++) for (let j = 0; j <= 10 - i; j++) nodes.push(node(`n${i}-${j}`, [`L${i}`]));
    const g = buildGraph(result(nodes));
    const reg = registryFor(g);
    const entries = legendEntries(g, reg);
    expect(entries).toHaveLength(9);
    expect(entries[0]).toMatchObject({ category: "L0", name: "L0", count: 11, slot: 0 });
    expect(entries[8]).toEqual({ category: null, name: "Other", count: 3 + 2, slot: null });
  });

  it("counts unlabelled nodes as Other and omits Other when empty", () => {
    const g1 = buildGraph(result([node("a", ["P"]), node("b")]));
    expect(legendEntries(g1, registryFor(g1)).map((e) => e.name)).toEqual(["P", "Other"]);
    const g2 = buildGraph(result([node("a", ["P"])]));
    expect(legendEntries(g2, registryFor(g2)).map((e) => e.name)).toEqual(["P"]);
  });

  it("under a filter, counts what is shown of each category that has nodes left out", () => {
    const g = buildGraph(result([node("a", ["P"]), node("b", ["P"]), node("c", ["P"]), node("d", ["Q"]), node("e"), node("f")]));
    const entries = legendEntries(g, registryFor(g), {}, new Set(["a", "e", "f"]));
    expect(entries.map((e) => [e.name, e.count, e.shown])).toEqual([
      ["P", 3, 2],
      ["Q", 1, undefined],
      ["Other", 2, 0],
    ]);
  });
});
