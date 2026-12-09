import { describe, expect, it } from "vitest";
import { graphData } from "../../src/graph/data.js";
import { leftOut } from "../../src/graph/shown.js";

const { nodes, edges } = graphData(
  [{ id: "a", properties: { year: 2001 } }, { id: "b", properties: { year: 2010 } }, { id: "c" }],
  [
    { id: "ab", source: "a", target: "b" },
    { id: "bc", source: "b", target: "c", properties: { year: 2020 } },
    { id: "ca", source: "c", target: "a" },
  ],
);

describe("what shown leaves out", () => {
  it("nothing, with no test given", () => {
    expect(leftOut(nodes, edges, {})).toEqual({ nodes: [], edges: [] });
  });

  it("the nodes outside an id set, and every edge with an end outside", () => {
    expect(leftOut(nodes, edges, { nodes: new Set(["a", "c"]) })).toEqual({ nodes: ["b"], edges: ["ab", "bc"] });
  });

  it("the nodes and edges a test refuses; an edge both of whose ends are in still fails its own test", () => {
    const before2015 = (item: { properties: Record<string, unknown> }) => typeof item.properties.year !== "number" || item.properties.year < 2015;
    expect(leftOut(nodes, edges, { nodes: before2015, edges: before2015 })).toEqual({ nodes: [], edges: ["bc"] });
    expect(leftOut(nodes, edges, { nodes: (n) => n.id !== "a", edges: new Set(["bc"]) })).toEqual({ nodes: ["a"], edges: ["ab", "ca"] });
  });

  it("judges a repeated id by its first row, the one the graph keeps", () => {
    const repeated = graphData(
      [{ id: "a", properties: { year: 2001 } }, { id: "a", properties: { year: 2020 } }, { id: "b" }],
      [
        { id: "ab", source: "a", target: "b", properties: { year: 2001 } },
        { id: "ab", source: "a", target: "b", properties: { year: 2020 } },
      ],
    );
    const before2015 = (item: { properties: Record<string, unknown> }) => typeof item.properties.year !== "number" || item.properties.year < 2015;
    expect(leftOut(repeated.nodes, repeated.edges, { nodes: before2015, edges: before2015 })).toEqual({ nodes: [], edges: [] });
  });

  it("skips a repeated edge row with a missing end, as the graph does, and judges the row it keeps", () => {
    const dangling = graphData(
      [{ id: "a" }, { id: "b" }],
      [
        { id: "ab", source: "a", target: "gone", properties: { year: 2001 } },
        { id: "ab", source: "a", target: "b", properties: { year: 2020 } },
      ],
    );
    const before2015 = (item: { properties: Record<string, unknown> }) => typeof item.properties.year !== "number" || item.properties.year < 2015;
    expect(leftOut(dangling.nodes, dangling.edges, { edges: before2015 })).toEqual({ nodes: [], edges: ["ab"] });
  });
});
