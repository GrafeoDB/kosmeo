import { MultiDirectedGraph } from "graphology";
import { describe, expect, it } from "vitest";
import { matchesHighlight, nearestInDirection, neighbourhood, nodesInBox } from "../../src/graph/interaction.js";
import type { GraphNode } from "../../src/graph/data.js";

const richard: GraphNode = { id: "n1", labels: ["Person", "Founder"], properties: { name: "Richard", age: 42, city: "Palo Alto" } };

describe("matchesHighlight", () => {
  it("hits on the display name, whatever the case", () => {
    expect(matchesHighlight(richard, "richard")).toBe(true);
    expect(matchesHighlight(richard, "CHAR")).toBe(true);
  });

  it("hits on a label", () => {
    expect(matchesHighlight(richard, "found")).toBe(true);
  });

  it("hits on a numeric property", () => {
    expect(matchesHighlight(richard, "42")).toBe(true);
  });

  it("misses on text that is nowhere on the node", () => {
    expect(matchesHighlight(richard, "Gavin")).toBe(false);
  });

  it("an empty text matches no node", () => {
    expect(matchesHighlight(richard, "")).toBe(false);
    expect(matchesHighlight({ id: "", labels: [], properties: {} }, "")).toBe(false);
  });
});

describe("nodesInBox", () => {
  const positions = new Map([
    ["a", { x: 0, y: 0 }],
    ["b", { x: 10, y: 10 }],
    ["c", { x: 5, y: 5 }],
    ["d", { x: 11, y: 5 }],
  ]);

  it("includes points on the boundary", () => {
    expect(nodesInBox(positions, { x0: 0, y0: 0, x1: 10, y1: 10 }).sort()).toEqual(["a", "b", "c"]);
  });

  it("works with an inverted box", () => {
    expect(nodesInBox(positions, { x0: 10, y0: 10, x1: 0, y1: 0 }).sort()).toEqual(["a", "b", "c"]);
    expect(nodesInBox(positions, { x0: 12, y0: 0, x1: 4, y1: 6 }).sort()).toEqual(["c", "d"]);
  });
});

describe("neighbourhood", () => {
  it("lists the node, its neighbours and each incident edge once, with a self-loop and parallel edges", () => {
    const graph = new MultiDirectedGraph();
    for (const id of ["a", "b", "c", "d"]) graph.addNode(id);
    graph.addDirectedEdgeWithKey("loop", "a", "a");
    graph.addDirectedEdgeWithKey("ab1", "a", "b");
    graph.addDirectedEdgeWithKey("ab2", "a", "b");
    graph.addDirectedEdgeWithKey("ca", "c", "a");
    graph.addDirectedEdgeWithKey("cd", "c", "d");
    const { nodes, edges } = neighbourhood(graph, "a");
    expect([...nodes].sort()).toEqual(["a", "b", "c"]);
    expect([...edges].sort()).toEqual(["ab1", "ab2", "ca", "loop"]);
  });
});

describe("matchesHighlight on vectors", () => {
  it("reads a Float32Array as its numbers, not as index keys", () => {
    const paper: GraphNode = { id: "p", labels: ["Paper"], properties: { embedding: new Float32Array([0.5, 0.25]) } };
    expect(matchesHighlight(paper, "0.25")).toBe(true);
    expect(matchesHighlight(paper, '"1"')).toBe(false);
  });
});

describe("nearestInDirection", () => {
  it("a node in the cone wins over one outside it at any distance", () => {
    const far = new Map([
      ["c", { x: 0, y: 0 }],
      ["side", { x: 1, y: 10 }],
      ["ahead", { x: 2_000_000, y: 0 }],
    ]);
    expect(nearestInDirection("c", far, "right")).toBe("ahead");
  });

  // Screen pixels, y down: a plus sign around c, with a far node straight right and a near one off to the side
  const points = new Map([
    ["c", { x: 0, y: 0 }],
    ["up", { x: 0, y: -10 }],
    ["down", { x: 2, y: 10 }],
    ["left", { x: -10, y: 1 }],
    ["right", { x: 30, y: 0 }],
    ["diagonal", { x: 12, y: 11 }],
  ]);

  it("picks the nearest node on the side of the arrow", () => {
    expect(nearestInDirection("c", points, "up")).toBe("up");
    expect(nearestInDirection("c", points, "down")).toBe("down");
    expect(nearestInDirection("c", points, "left")).toBe("left");
  });

  it("counts the distance off the arrow's axis double, so a far node in line beats a near one off to the side", () => {
    // diagonal scores 12^2 + (2*11)^2 = 628 against right's 30^2 = 900; further off the axis (12^2 + 40^2 = 1744) it loses
    expect(nearestInDirection("c", points, "right")).toBe("diagonal");
    const inLine = new Map(points).set("diagonal", { x: 12, y: 20 });
    expect(nearestInDirection("c", inLine, "right")).toBe("right");
  });

  it("is null when nothing lies that way, and for an unknown start", () => {
    expect(
      nearestInDirection(
        "up",
        new Map([
          ["up", { x: 0, y: 0 }],
          ["c", { x: 0, y: 5 }],
        ]),
        "up",
      ),
    ).toBeNull();
    expect(nearestInDirection("nope", points, "up")).toBeNull();
  });

  it("never returns the start, nor a node on the same spot", () => {
    const stacked = new Map([
      ["a", { x: 0, y: 0 }],
      ["b", { x: 0, y: 0 }],
    ]);
    for (const d of ["up", "down", "left", "right"] as const) expect(nearestInDirection("a", stacked, d)).toBeNull();
  });

  it("prefers a node within 45 degrees of the arrow, and falls back to the rest of that side", () => {
    // below (2, 10) scores 404 against far's 2500, but lies nearly straight down
    expect(
      nearestInDirection(
        "c",
        new Map([
          ["c", { x: 0, y: 0 }],
          ["below", { x: 2, y: 10 }],
          ["far", { x: 50, y: 0 }],
        ]),
        "right",
      ),
    ).toBe("far");
    expect(
      nearestInDirection(
        "c",
        new Map([
          ["c", { x: 0, y: 0 }],
          ["below", { x: 2, y: 10 }],
        ]),
        "right",
      ),
    ).toBe("below");
  });

  it("breaks a tie by the order given", () => {
    const tie = new Map([
      ["c", { x: 0, y: 0 }],
      ["first", { x: 5, y: 3 }],
      ["second", { x: 5, y: -3 }],
    ]);
    expect(nearestInDirection("c", tie, "right")).toBe("first");
  });
});
