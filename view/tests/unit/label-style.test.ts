import { describe, expect, it } from "vitest";
import {
  applyStyles,
  buildGraph,
  CategoryRegistry,
  countBy,
  legendEntries,
  nodeSize,
  propertyKeysOf,
  SIZE_PX,
  type GraphData,
  type GraphEdge,
  type GraphNode,
} from "../../src/index.js";
import { drawnSize, styleSize } from "../../src/graph/shapes.js";

const counts = (o: Record<string, number>) => new Map(Object.entries(o));
const node = (id: string, labels: string[] = [], properties: Record<string, unknown> = {}): GraphNode => ({ id, labels, properties });
const edge = (id: string, source: string, target: string): GraphEdge => ({ id, type: "KNOWS", source, target, properties: {} });
const result = (nodes: GraphNode[], edges: GraphEdge[] = []): GraphData => ({ nodes, edges });
const capRes = () => result([node("r", ["Person"], { name: "Richard", id: { n: 9007199254740993n } })]);

describe("CategoryRegistry.setSlot", () => {
  it("setSlot to a held slot swaps the two categories", () => {
    const r = new CategoryRegistry();
    r.assign(counts({ Person: 5, Company: 3, Topic: 1 }));
    expect([r.slot("Person"), r.slot("Company")]).toEqual([0, 1]);
    r.setSlot("Person", 1);
    expect(r.slot("Person")).toBe(1);
    expect(r.slot("Company")).toBe(0);
    expect(r.slot("Topic")).toBe(2);

    // A category in Other that takes a held slot sends the holder to Other
    r.setSlot("Topic", "other");
    r.setSlot("Topic", 1);
    expect(r.slot("Topic")).toBe(1);
    expect(r.slot("Person")).toBeNull();
  });

  it("setSlot other frees the slot, and automatic assignment does not reuse it", () => {
    const r = new CategoryRegistry();
    r.assign(counts({ Person: 5, Company: 3 }));
    r.setSlot("Person", "other");
    expect(r.slot("Person")).toBeNull();
    r.assign(counts({ City: 9 }));
    // Slot 0 is free but was given before: the new category gets the next slot never handed out
    expect(r.slot("City")).toBe(2);
    // A later automatic pass does not take Person out of Other
    r.assign(counts({ Person: 5 }));
    expect(r.slot("Person")).toBeNull();
    // The freed slot is given by a user choice
    r.setSlot("Company", 0);
    expect(r.slot("Company")).toBe(0);
  });

  it("a slot chosen before any assignment is skipped by automatic assignment", () => {
    const r = new CategoryRegistry();
    r.setSlot("Person", 0);
    r.assign(counts({ Company: 9, Person: 1 }));
    expect(r.slot("Person")).toBe(0);
    expect(r.slot("Company")).toBe(1);
  });

  it("reset puts a category back on its automatic slot, swapping with the holder", () => {
    const r = new CategoryRegistry();
    r.assign(counts({ Person: 5, Company: 3 }));
    r.setSlot("Person", 1);
    expect(r.reset("Person")).toBe("Company");
    expect([r.slot("Person"), r.slot("Company")]).toEqual([0, 1]);
  });
});

describe("applyStyles", () => {
  const people = () =>
    result(
      [
        node("a", ["Person"], { name: "Richard", email: "richard@example.org" }),
        node("b", ["Person"], { name: "Gilfoyle" }),
        node("c", ["Company"], { name: "Pied Piper", city: "Palo Alto" }),
        node("d", ["Company"], { name: "Globex" }),
      ],
      [edge("e1", "a", "b"), edge("e2", "a", "c"), edge("e3", "a", "d")],
    );

  it("a caption property holding an object with a bigint still captions the node", () => {
    const g = buildGraph(capRes());
    applyStyles(g, capRes(), { Person: { caption: "id" } });
    expect(g.getNodeAttribute("r", "label")).toBe('{"n":"9007199254740993"}');
  });

  it("applyStyles sets the caption from the chosen property, falling back to displayName when the node lacks it", () => {
    const res = people();
    const g = buildGraph(res);
    applyStyles(g, res, { Person: { caption: "email" } });
    expect(g.getNodeAttribute("a", "label")).toBe("richard@example.org");
    expect(g.getNodeAttribute("b", "label")).toBe("Gilfoyle");
    expect(g.getNodeAttribute("c", "label")).toBe("Pied Piper");
    // Removing the style brings the automatic caption back
    applyStyles(g, res, {});
    expect(g.getNodeAttribute("a", "label")).toBe("Richard");
  });

  it("applyStyles sets fixed sizes and keeps auto by degree", () => {
    const res = people();
    const g = buildGraph(res);
    applyStyles(g, res, { Person: { size: "large" }, Company: { size: "auto" } });
    expect(g.getNodeAttribute("a", "size")).toBe(SIZE_PX.large);
    expect(g.getNodeAttribute("b", "size")).toBe(SIZE_PX.large);
    expect(g.getNodeAttribute("c", "size")).toBe(nodeSize(1));
    applyStyles(g, res, { Company: { size: "small" } });
    expect(g.getNodeAttribute("a", "size")).toBe(nodeSize(3));
    expect(g.getNodeAttribute("c", "size")).toBe(SIZE_PX.small);
    expect(SIZE_PX).toEqual({ small: 5, medium: 8, large: 12 });
  });

  it("applyStyles writes each label's shape (circle without one) and a size given in pixels", () => {
    const res = people();
    const g = buildGraph(res);
    applyStyles(g, res, { Person: { shape: "square", size: 6 }, Company: { shape: "diamond", size: 7 } });
    expect([g.getNodeAttribute("a", "shape"), g.getNodeAttribute("a", "size")]).toEqual(["square", 6]);
    // A diamond is the square of its size turned 45 degrees: Sigma draws it from its tips, at size times the root of 2
    expect(g.getNodeAttribute("c", "shape")).toBe("diamond");
    expect(g.getNodeAttribute("c", "size")).toBeCloseTo(7 * Math.SQRT2, 9);
    applyStyles(g, res, {});
    expect(new Set(g.mapNodes((_id, attrs) => attrs.shape))).toEqual(new Set(["circle"]));
  });

  it("framed, a circle or square is drawn half its ring larger, so the ring is centred on its edge as the home page's stroke is", () => {
    const res = people();
    const g = buildGraph(res);
    applyStyles(g, res, { Person: { size: 6 }, Company: { shape: "diamond", size: 7 } });
    // r 6: a 1.5-unit ring centred on r ends 0.75 outside it, and a lit 2.2-unit one 1.1
    expect([g.getNodeAttribute("a", "framedSize"), g.getNodeAttribute("a", "framedLitSize")]).toEqual([6.75, 7.1]);
    // At a box scale of 2: the outer edge 13.5 px from the centre, the ring 3 px wide, the fill ending at r - 0.75
    const px = 2;
    const outer = g.getNodeAttribute("a", "framedSize") * px;
    expect(outer).toBe(13.5);
    expect((outer - 1.5 * px) / px).toBe(6 - 0.75);
    // A diamond's tips already end where the home page's rounded, stroked tips do: no change
    expect(g.getNodeAttribute("c", "framedSize")).toBe(g.getNodeAttribute("c", "size"));
    expect(g.getNodeAttribute("c", "framedLitSize")).toBe(g.getNodeAttribute("c", "size"));
  });

  it("a square and a diamond of one size are one square, turned: the same area, the diamond's tips at size times the root of 2", () => {
    const size = 7;
    // Sigma's square spans its drawn size each way from the centre; its diamond has its tips at the drawn size
    const square = drawnSize("square", size);
    const diamond = drawnSize("diamond", size);
    expect((2 * square) ** 2).toBeCloseTo(2 * diamond ** 2, 9);
    // Sigma's diamond has its tips at its drawn size
    expect(diamond).toBeCloseTo(7 * Math.SQRT2, 9);
    // The 3D view draws spheres at the style's size, whatever the shape
    expect([styleSize("diamond", diamond), styleSize("square", square), styleSize("circle", drawnSize("circle", size))]).toEqual([expect.closeTo(7, 9), 7, 7]);
  });

  it("applyStyles never moves a node", () => {
    const res = people();
    const g = buildGraph(res);
    g.setNodeAttribute("a", "x", 41);
    g.setNodeAttribute("a", "y", -7);
    const before = g.mapNodes((id, attrs) => [id, attrs.x, attrs.y]);
    applyStyles(g, res, { Person: { caption: "email", size: "large", slot: 3 }, Company: { size: "small" } });
    expect(g.mapNodes((id, attrs) => [id, attrs.x, attrs.y])).toEqual(before);
  });
});

describe("legendEntries with styles", () => {
  it("a label moved to Other keeps its own entry, so its swatch stays to change it back", () => {
    const res = result([node("a", ["Person"]), node("b", ["Person"]), node("c", ["Company"]), node("d")]);
    const g = buildGraph(res);
    const r = new CategoryRegistry();
    r.assign(countBy(g.nodes(), (id) => g.getNodeAttribute(id, "category") ?? undefined));
    r.setSlot("Person", "other");
    expect(legendEntries(g, r, { Person: { slot: "other" } }).map((e) => [e.name, e.count])).toEqual([
      ["Company", 1],
      ["Person", 2],
      ["Other", 1],
    ]);
    // Without the styles, Person counts into Other as before
    expect(legendEntries(g, r).map((e) => [e.name, e.count])).toEqual([
      ["Company", 1],
      ["Other", 3],
    ]);
  });
});

describe("propertyKeysOf", () => {
  it("propertyKeysOf lists a label's keys, sorted and unique", () => {
    const res = result([
      node("a", ["Person"], { name: "Richard", age: 30 }),
      node("b", ["Person", "Founder"], { name: "Gilfoyle", city: "Palo Alto" }),
      node("c", ["Company"], { name: "Pied Piper", founded: 1999 }),
      node("a", ["Person"], { name: "Richard", age: 30 }),
    ]);
    expect(propertyKeysOf(res, "Person")).toEqual(["age", "city", "name"]);
    expect(propertyKeysOf(res, "Company")).toEqual(["founded", "name"]);
    expect(propertyKeysOf(res, "Missing")).toEqual([]);
  });
});
