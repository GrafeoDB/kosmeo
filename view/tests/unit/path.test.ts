import { describe, expect, it } from "vitest";
import { mergeGraph } from "../../src/graph/data.ts";
import { readFileSync } from "node:fs";
import { contrast } from "../../src/theme/contrast.ts";
import { findPath, pathEdges, pathStatus, withAnswer, type PathLeg } from "../../src/path/index.ts";

const graph = (edges: [string, string][], extra: string[] = []) => {
  const ids = new Set([...edges.flat(), ...extra]);
  return {
    nodes: [...ids].map((id) => ({ id })),
    edges: edges.map(([source, target]) => ({ source, target })),
  };
};

// a - b - c - d, and e on its own
const line = graph(
  [
    ["a", "b"],
    ["b", "c"],
    ["c", "d"],
  ],
  ["e"],
);

describe("findPath", () => {
  it("gives nothing for fewer than two selected", () => {
    expect(findPath(line, [])).toBeNull();
    expect(findPath(line, ["a"])).toBeNull();
  });

  it("puts the same node at 0 hops", () => {
    expect(findPath(line, ["b", "b"])).toEqual({
      status: "connected",
      hops: 0,
      path: ["b"],
      legs: [{ status: "connected", from: "b", to: "b", hops: 0, path: ["b"] }],
    });
  });

  it("puts neighbours at 1 hop", () => {
    const found = findPath(line, ["a", "b"]);
    expect(found?.hops).toBe(1);
    expect(found?.path).toEqual(["a", "b"]);
  });

  it("finds the shortest path, not the first", () => {
    const shortcut = graph([
      ["a", "b"],
      ["b", "c"],
      ["c", "d"],
      ["a", "d"],
    ]);
    expect(findPath(shortcut, ["a", "d"])?.path).toEqual(["a", "d"]);
  });

  it("says not connected in the loaded graph when no path exists", () => {
    expect(findPath(line, ["a", "e"])).toEqual({
      status: "not-connected-in-loaded-graph",
      hops: null,
      path: [],
      legs: [{ status: "not-connected-in-loaded-graph", from: "a", to: "e", hops: null, path: [] }],
    });
  });

  it("says not connected in the loaded graph for an id the graph doesn't hold", () => {
    expect(findPath(line, ["a", "z"])?.status).toBe("not-connected-in-loaded-graph");
  });

  it("follows edges both ways unless directed", () => {
    expect(findPath(line, ["d", "a"])?.path).toEqual(["d", "c", "b", "a"]);
    expect(findPath(line, ["d", "a"], { directed: true })?.status).toBe("not-connected-in-loaded-graph");
    expect(findPath(line, ["a", "d"], { directed: true })?.hops).toBe(3);
  });

  it("counts parallel edges as one hop", () => {
    const multi = graph([
      ["a", "b"],
      ["a", "b"],
      ["b", "a"],
    ]);
    expect(findPath(multi, ["a", "b"])?.hops).toBe(1);
    expect(findPath(multi, ["b", "a"], { directed: true })?.hops).toBe(1);
  });

  it("ignores self-loops", () => {
    const loops = graph([
      ["a", "a"],
      ["a", "b"],
      ["b", "b"],
    ]);
    expect(findPath(loops, ["a", "b"])?.path).toEqual(["a", "b"]);
    expect(findPath(loops, ["a", "a"])?.hops).toBe(0);
  });

  it("walks three selected in selection order, with the hops per leg", () => {
    const found = findPath(line, ["c", "a", "d"]);
    expect(found?.legs).toEqual([
      { status: "connected", from: "c", to: "a", hops: 2, path: ["c", "b", "a"] },
      { status: "connected", from: "a", to: "d", hops: 3, path: ["a", "b", "c", "d"] },
    ]);
    expect(found?.hops).toBe(5);
    expect(found?.path).toEqual(["c", "b", "a", "b", "c", "d"]);
  });

  it("keeps the legs that connect when one doesn't", () => {
    const found = findPath(line, ["a", "b", "e"]);
    expect(found?.status).toBe("not-connected-in-loaded-graph");
    expect(found?.legs.map((leg) => leg.hops)).toEqual([1, null]);
    expect(found?.legs.map((leg) => leg.status)).toEqual(["connected", "not-connected-in-loaded-graph"]);
    expect(found?.path).toEqual([]);
  });
});

describe("pathStatus", () => {
  const leg = (status: PathLeg["status"]): PathLeg => ({ status, from: "a", to: "b", hops: null, path: [] });

  it("follows the legs, the app's not-connected first", () => {
    expect(pathStatus([leg("connected"), leg("connected")])).toBe("connected");
    expect(pathStatus([leg("connected"), leg("not-connected-in-loaded-graph")])).toBe("not-connected-in-loaded-graph");
    expect(pathStatus([leg("not-connected-in-loaded-graph"), leg("not-connected")])).toBe("not-connected");
  });
});

describe("pathEdges", () => {
  const edges = [
    { id: "ab", source: "a", target: "b" },
    { id: "ab2", source: "a", target: "b" },
    { id: "cb", source: "c", target: "b" },
    { id: "bb", source: "b", target: "b" },
    { id: "cd", source: "c", target: "d" },
  ];

  it("lights every edge between consecutive nodes, parallel ones too, either way round", () => {
    expect(pathEdges(edges, ["a", "b", "c"])).toEqual(["ab", "ab2", "cb"]);
  });

  it("only the way the path goes when directed, never a self-loop", () => {
    expect(pathEdges(edges, ["a", "b", "c"], true)).toEqual(["ab", "ab2"]);
    expect(pathEdges(edges, ["b", "b"])).toEqual([]);
  });
});

describe("withAnswer", () => {
  it("marks the legs the database could not connect, and the path with them", () => {
    const result = findPath(line, ["a", "b", "e"])!;
    expect(withAnswer(result, [false, false])).toBe(result);
    const answered = withAnswer(result, [false, true]);
    expect(answered.status).toBe("not-connected");
    expect(answered.legs.map((one) => one.status)).toEqual(["connected", "not-connected"]);
    expect(answered).toMatchObject({ hops: null, path: [] });
  });
});

describe("mergeGraph", () => {
  it("adds what is new by id, keeping the graph's own objects and order, and gives the graph back when nothing is", () => {
    const a = { id: "a" };
    const data = { nodes: [a], edges: [{ id: "e1", source: "a", target: "a" }] };
    expect(mergeGraph(data, { nodes: [{ id: "a", labels: ["X"] }], edges: [{ id: "e1", source: "a", target: "a" }] })).toBe(data);
    const merged = mergeGraph(data, {
      nodes: [{ id: "b" }, { id: "b" }],
      edges: [
        { source: "a", target: "b" },
        { source: "a", target: "b" },
      ],
    });
    expect(merged.nodes[0]).toBe(a);
    expect(merged.nodes.map((n) => n.id)).toEqual(["a", "b"]);
    expect(merged.edges).toHaveLength(2);
  });
});

describe("the path's badges", () => {
  // A badge is the foreground on the surface (graph.css), in both themes of the kit's tokens (vitest runs in view/)
  const blocks = readFileSync("src/styles/tokens.css", "utf8").split("}").slice(0, 2);
  const token = (block: string, name: string) => block.match(new RegExp(`--gu-${name}: (#[0-9a-f]{6});`))![1];

  it.each([
    ["dark", 0],
    ["light", 1],
  ])("keep 4.5:1 between their text and their background in %s", (_theme, at) => {
    const block = blocks[at];
    expect(contrast(token(block, "foreground"), token(block, "surface"))).toBeGreaterThanOrEqual(4.5);
  });
});
