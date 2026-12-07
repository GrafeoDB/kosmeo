import { describe, expect, it } from "vitest";
import { findPath, pathStatus, type PathLeg } from "../../src/path/index.ts";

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
