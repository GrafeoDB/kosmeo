import { describe, expect, it, vi } from "vitest";
import { autoLinkDistance, SPHERE_RADIUS, type Point3 } from "../../src/graph3d/space.js";
import { startLayout3d } from "../../src/graph3d/scene3d.js";
import type { LayerData } from "../../src/graph/layers.js";
import type { Globe } from "../../src/location/places.js";

// kosmeo with a 3D name: "ball" lays node i at (i, 2i, 3i); "orbit" isn't built, as a KosmeoError says; with hide,
// the nodes of type 1 go behind
const seen = vi.hoisted(() => ({ options: [] as Record<string, unknown>[], refuse: "" }));
vi.mock("kosmeo/asset", () => {
  class Options {
    free() {}
  }
  for (const name of [
    "preset",
    "seed",
    "size",
    "captions",
    "edgeLength",
    "measures",
    "dimensions",
    "types",
    "nodeType",
    "edgeType",
    "hide",
    "previous",
    "pinned",
  ])
    Object.defineProperty(Options.prototype, name, { value: undefined, writable: true });
  class Layout {
    n: number;
    engine = "force";
    nodeType?: Uint32Array;
    constructor(nodeCount: number, _edges: unknown, options: Record<string, unknown>) {
      seen.options.push({ ...options });
      if (options.preset === "orbit" || options.preset === seen.refuse)
        throw Object.assign(new Error("orbit isn't built yet"), { name: "KosmeoError", code: "NotImplemented", detail: {} });
      this.n = nodeCount;
      if (options.hide) this.nodeType = options.nodeType as Uint32Array;
    }
    step() {
      return true;
    }
    progress() {
      return { fraction: 1, iterations: 1, expectedIterations: 1, level: 0, levels: 1 };
    }
    positions() {
      return new Float32Array(this.n * 3);
    }
    result() {
      const positions = Float32Array.from({ length: this.n * 3 }, (_, k) => Math.floor(k / 3) * ((k % 3) + 1));
      const nodeType = this.nodeType;
      if (!nodeType) return { positions, free() {} };
      const layer = Int8Array.from(nodeType, (t) => (t === 1 ? -1 : 0));
      return {
        positions,
        layer,
        opacity: Float32Array.from(layer, (l) => (l < 0 ? 0.25 : 1)),
        derived: new Uint32Array(0),
        hidden: { kind: "node", type: "Tag", score: 1, candidates: [] },
        free() {},
      };
    }
    free() {}
  }
  return { default: async () => {}, backend: () => "wasm", Options, Layout };
});

const nodes = [{ id: "a", size: 8 }, { id: "b", size: 16 }, { id: "c" }];
const edges: [string, string][] = [
  ["a", "b"],
  ["b", "c"],
];

/** The run's last positions, and what kosmeo refused on the way. */
function lay(preset: string): Promise<{ placed: Map<string, Point3>; refused: { error: string; code?: string }[] }> {
  const refused: { error: string; code?: string }[] = [];
  return new Promise((resolve) => {
    startLayout3d(nodes, edges, { progress: false, preset, onRefused: (f) => refused.push(f) }, (placed, done) => done && resolve({ placed, refused }));
  });
}

describe("startLayout3d with a kosmeo 3D name", () => {
  it("draws kosmeo's positions, 3 per node, in the force layout's units", async () => {
    seen.options.length = 0;
    const { placed, refused } = await lay("ball");
    expect(refused).toEqual([]);
    expect([...placed]).toEqual([
      ["a", [0, 0, 0]],
      ["b", [1, 2, 3]],
      ["c", [2, 4, 6]],
    ]);
    const unit = autoLinkDistance(3);
    expect(seen.options[0]).toMatchObject({ preset: "ball", edgeLength: unit });
    expect([...(seen.options[0].size as Float32Array)]).toEqual([unit * SPHERE_RADIUS, unit * SPHERE_RADIUS * 2, unit * SPHERE_RADIUS].map(Math.fround));
  });

  it("asks for 3 dimensions, so a 2D preset that has a 3D form (classic, tree) lays out in 3D", async () => {
    seen.options.length = 0;
    const { placed } = await lay("classic");
    expect(seen.options[0]).toMatchObject({ preset: "classic", dimensions: 3 });
    expect(placed.get("c")).toEqual([2, 4, 6]);
  });

  it("asks kosmeo to hide a type, with each node's and edge's type, and hands back its layers", async () => {
    seen.options.length = 0;
    const hide = { choice: { node: "Tag" }, nodeTypes: ["Person", "Tag", "Person"], edgeTypes: ["TAGGED", "KNOWS"] };
    const layers = await new Promise<LayerData | undefined>((resolve) => {
      startLayout3d(nodes, edges, { progress: false, preset: "classic", hide }, (_placed, done, end) => done && resolve(end?.layers));
    });
    expect(seen.options[0]).toMatchObject({ hide: { node: "Tag" }, types: ["Person", "Tag", "TAGGED", "KNOWS"] });
    expect([...(seen.options[0].nodeType as Uint32Array)]).toEqual([0, 1, 0]);
    expect([...(seen.options[0].edgeType as Uint32Array)]).toEqual([2, 3]);
    expect([...layers!.layer]).toEqual([0, -1, 0]);
    expect(layers!.hidden).toMatchObject({ kind: "node", type: "Tag" });
  });

  it("says a name kosmeo refuses, then lays out with classic", async () => {
    seen.options.length = 0;
    const { placed, refused } = await lay("orbit");
    expect(refused).toEqual([expect.objectContaining({ error: "orbit isn't built yet", code: "NotImplemented" })]);
    expect(seen.options.map((o) => o.preset)).toEqual(["orbit", "classic"]);
    expect(placed.get("c")).toEqual([2, 4, 6]);
  });

  it("lays out with classic when no layout is given, and says so when kosmeo refuses classic too", async () => {
    seen.options.length = 0;
    await new Promise((resolve) => startLayout3d(nodes, edges, { progress: false }, (_placed, done) => done && resolve(null)));
    expect(seen.options[0]).toMatchObject({ preset: "classic", dimensions: 3 });
    seen.refuse = "classic";
    try {
      const failed = await new Promise<{ error: string }>((resolve) => {
        startLayout3d(nodes, edges, { progress: false, preset: "orbit", onFailed: resolve }, () => resolve({ error: "laid out" }));
      });
      expect(failed.error).toBe("orbit isn't built yet");
    } finally {
      seen.refuse = "";
    }
  });
});

describe("located nodes in 3D", () => {
  const at = new Map<string, Point3>([
    ["a", [0, 0, 10]],
    ["b", [10, 0, 0]],
  ]);
  const layOut = (globe: Globe | null) =>
    new Promise<Map<string, Point3>>((resolve) => {
      startLayout3d(nodes, edges, { progress: false, places: { at, globe } }, (positions, done) => done && resolve(positions));
    });

  it("asks kosmeo to hold them and to place the others, and keeps them exactly where they are", async () => {
    const placed = await layOut(null);

    const { previous, pinned } = seen.options.at(-1)!;
    expect([...(previous as Float32Array)]).toEqual([0, 0, 10, 10, 0, 0, NaN, NaN, NaN]);
    expect([...(pinned as Uint8Array)]).toEqual([1, 1, 0]);
    expect([placed.get("a"), placed.get("b")]).toEqual([at.get("a"), at.get("b")]);
  });

  it("with multilevel, holds them there; refused, classic holds them in its place", async () => {
    const run = (preset: string) =>
      new Promise<void>((resolve) => startLayout3d(nodes, edges, { progress: false, preset, places: { at, globe: null } }, (_p, done) => done && resolve()));
    seen.options.length = 0;
    await run("multilevel");
    expect(seen.options.map((o) => o.preset)).toEqual(["multilevel"]);
    expect([...(seen.options[0].pinned as Uint8Array)]).toEqual([1, 1, 0]);
    seen.refuse = "multilevel";
    try {
      seen.options.length = 0;
      await run("multilevel");
    } finally {
      seen.refuse = "";
    }
    expect(seen.options.map((o) => o.preset)).toEqual(["multilevel", "classic"]);
    expect([...(seen.options[1].pinned as Uint8Array)]).toEqual([1, 1, 0]);
  });

  it("puts the others above the ground, where kosmeo has them inside the globe", async () => {
    const radius = 100;

    const placed = await layOut({ centre: [0, 0, 0], radius, facing: [0, 0, 1] });

    // kosmeo's place for c is (2, 4, 6), in the middle of the globe
    expect(Math.hypot(...placed.get("c")!)).toBeGreaterThan(radius + autoLinkDistance(nodes.length) - 1e-6);
  });
});
