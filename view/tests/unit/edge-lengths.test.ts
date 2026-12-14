import { describe, expect, it } from "vitest";
import { graphData } from "../../src/graph/data.js";
import { startEngineLayout, type EnginePreset, type LayoutFallback } from "../../src/graph/layout.js";
import { buildGraph } from "../../src/graph/model.js";

// kosmeo itself, on this thread (jsdom has no workers): it refuses edgeLengths that don't match the edges

const nodes = ["a", "b", "c", "d"].map((id) => ({ id }));
const ab = { id: "ab", source: "a", target: "b" };
const bc = { id: "bc", source: "b", target: "c" };
const cd = { id: "cd", source: "c", target: "d" };
const gone = { id: "gone", source: "b", target: "not here" };

/** The graph laid out with a length per edge, `warm` from a, b and c as an expansion to d: what drew it, each fallback and the positions. */
async function drawn(edges: (typeof ab)[], lengths: number[], preset: EnginePreset = "stress", warm = false) {
  const previous = new Map(["a", "b", "c"].map((id, i) => [id, { x: i * 55, y: 0 }]));
  const graph = buildGraph(graphData(nodes, edges));
  const fallbacks: LayoutFallback[] = [];
  let drew: string | undefined;
  await new Promise<void>((resolve) => {
    const run = startEngineLayout(
      graph,
      preset,
      () => {
        drew = run.ran?.(performance.now())?.preset;
        resolve();
      },
      undefined,
      { onFallback: (f) => void fallbacks.push(f), detached: true },
      undefined,
      null,
      warm ? { previous, pinned: new Set(), anchor: "c" } : null,
      null,
      { edgeLengths: Float32Array.from(lengths) },
    );
  });
  return { drew, fallbacks, at: graph.mapNodes((_id, { x, y }) => [x, y]) };
}

describe("edgeLengths in layoutOptions", () => {
  it("lose the entry of an edge the view leaves out, so each drawn edge keeps its own length", async () => {
    // One without both its ends, and one whose id is there already
    const given = await drawn([ab, gone, bc, { ...cd, id: "ab" }, cd], [1, 9, 3, 9, 1]);
    expect(given.fallbacks).toEqual([]);
    expect(given.drew).toBe("stress");
    expect(given.at).toEqual((await drawn([ab, bc, cd], [1, 3, 1])).at);
    expect(given.at).not.toEqual((await drawn([ab, bc, cd], [1, 1, 3])).at);
  });

  it("go to kosmeo as given when they don't match the app's edges, so it refuses them", async () => {
    const { fallbacks } = await drawn([ab, gone, bc, cd], [1, 3]);
    expect(fallbacks).toHaveLength(1);
    expect(fallbacks[0]).toMatchObject({ preset: "stress", ran: "classic" });
    expect(fallbacks[0].error).toMatch(/edge_?lengths/i);
  });

  it("stay out of a warm start the view runs as classic, which takes none; classic asked for by name is refused still", async () => {
    const expanded = await drawn([ab, bc, cd], [1, 3, 1], "stress", true);
    expect(expanded.fallbacks).toEqual([]);
    expect(expanded.drew).toBe("classic");
    for (const warm of [false, true]) {
      const { fallbacks } = await drawn([ab, bc, cd], [1, 3, 1], "classic", warm);
      expect(fallbacks).toHaveLength(1);
      expect(fallbacks[0]).toMatchObject({ preset: "classic", code: "Unsupported" });
    }
  });
});
