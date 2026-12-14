import { afterEach, describe, expect, it, vi } from "vitest";
import { ranOf, serve, type EngineRequest } from "../../src/graph/engine-run.js";

// kosmeo stand-ins: Options with the settings this build has, a Layout done after one step
class Options {
  free() {}
}
Object.assign(Options.prototype, { preset: 0, measures: 0, types: 0, nodeType: 0, edgeType: 0, hide: 0, leafStacking: 0, place: 0, tuning: 0, restarts: 0 });
// The options the last Layout was given
const given = vi.hoisted(() => ({ value: {} as Record<string, unknown> }));
const hidden = vi.hoisted(() => ({ value: null as unknown }));
// The result's newer fields (hiddenTypes, hideCandidates, drawnAs); a build before them has none
const more = vi.hoisted(() => ({ value: {} as Record<string, unknown> }));
class Layout {
  n: number;
  constructor(n: number, _edges: unknown, options: Record<string, unknown>) {
    this.n = n;
    given.value = { ...options };
  }
  step() {
    return true;
  }
  positions() {
    return new Float32Array(this.n * 2);
  }
  result() {
    return {
      positions: new Float32Array(this.n * 2),
      layer: new Int8Array(this.n),
      opacity: new Float32Array(this.n).fill(1),
      derived: new Uint32Array(),
      hidden: hidden.value,
      ...more.value,
      free() {},
    };
  }
  free() {}
}

const request = (more: Partial<EngineRequest>): EngineRequest => ({
  nodeCount: 3,
  edges: Uint32Array.of(0, 1, 0, 2, 1, 2),
  preset: "classic",
  seed: 1,
  size: new Float32Array(3),
  captions: null,
  edgeLength: 55,
  frame: null,
  previous: null,
  pinned: null,
  anchor: null,
  capMs: 1000,
  progress: false,
  progressMs: 0,
  ...more,
});

describe("a layout kosmeo refuses", () => {
  afterEach(() => vi.restoreAllMocks());

  it("is one failure with kosmeo's code and detail for a KosmeoError, and the message alone for any other error", async () => {
    const refusal = Object.assign(new Error("focus takes at most 999 nodes"), { name: "KosmeoError", code: "TooLarge", detail: { most: 999 } });
    const thrown: { value: unknown } = { value: refusal };
    class Refusing extends Layout {
      constructor(n: number, edges: unknown, options: Record<string, unknown>) {
        super(n, edges, options);
        throw thrown.value;
      }
    }
    const sent: unknown[] = [];
    vi.spyOn(self, "postMessage").mockImplementation((message: unknown) => void sent.push(message));
    serve(async () => {}, Refusing as never, Options as never, "wasm");
    const ask = () => (self.onmessage as unknown as (e: { data: EngineRequest }) => Promise<void>)({ data: request({}) });
    await ask();
    thrown.value = new TypeError("expected a Float32Array");
    await ask();
    expect(sent.filter((m) => typeof m === "object" && m !== null && "error" in m)).toEqual([
      { error: "focus takes at most 999 nodes", code: "TooLarge", detail: { most: 999 } },
      { error: "expected a Float32Array" },
    ]);
  });

  it("frees its options also when the layout refuses them", async () => {
    let freed = 0;
    class Counted extends Options {
      free() {
        freed++;
      }
    }
    class Refusing extends Layout {
      constructor(n: number, edges: unknown, options: Record<string, unknown>) {
        super(n, edges, options);
        throw new Error("refused");
      }
    }
    vi.spyOn(self, "postMessage").mockImplementation(() => {});
    serve(async () => {}, Refusing as never, Counted as never, "wasm");
    await (self.onmessage as unknown as (e: { data: EngineRequest }) => Promise<void>)({ data: request({}) });
    expect(freed).toBe(1);
  });

  it("a run that throws once started (a panic in kosmeo's build) is one failure, not an unanswered request", async () => {
    let freed = 0;
    class Panicking extends Layout {
      step(): boolean {
        throw new Error("RuntimeError: unreachable");
      }
      free() {
        freed++;
      }
    }
    const sent: unknown[] = [];
    vi.spyOn(self, "postMessage").mockImplementation((message: unknown) => void sent.push(message));
    serve(async () => {}, Panicking as never, Options as never, "wasm");
    await (self.onmessage as unknown as (e: { data: EngineRequest }) => Promise<void>)({ data: request({}) });
    expect(sent.filter((m) => typeof m === "object" && m !== null && !("ready" in m) && !("canDrag" in m))).toEqual([{ error: "RuntimeError: unreachable" }]);
    expect(freed).toBe(1);
  });
});

/** Every message the worker posted for one request. */
async function messages(data: EngineRequest) {
  const sent: Record<string, unknown>[] = [];
  vi.spyOn(self, "postMessage").mockImplementation((message: unknown) => void sent.push(message as never));
  serve(async () => {}, Layout as never, Options as never, "wasm");
  await (self.onmessage as unknown as (e: { data: EngineRequest }) => Promise<void>)({ data });
  return sent;
}

async function run(data: EngineRequest) {
  const sent: { layers?: { edgeLayer?: Int8Array; hidden: unknown; hideCandidates?: unknown }; drawn?: unknown }[] = [];
  vi.spyOn(self, "postMessage").mockImplementation((message: unknown) => void sent.push(message as never));
  serve(async () => {}, Layout as never, Options as never, "wasm");
  await (self.onmessage as unknown as (e: { data: EngineRequest }) => Promise<void>)({ data });
  const done = sent.find((m) => "layers" in m);
  if (!done) throw new Error(`no final message: ${JSON.stringify(sent)}`);
  return done;
}

afterEach(() => {
  vi.restoreAllMocks();
  more.value = {};
});

describe("the engine worker's layers", () => {
  it("puts the edges of a hidden relationship type on the lower layer (kosmeo's layers are per node)", async () => {
    hidden.value = { kind: "edge", type: "KNOWS", score: 1, hiddenNodes: 0, candidates: [] };
    const types = ["Person", "KNOWS", "LIVES_IN"];
    const done = await run(request({ hide: "auto", types, nodeType: Uint32Array.of(0, 0, 0), edgeType: Uint32Array.of(1, 2, 1) }));
    expect([...done.layers!.edgeLayer!]).toEqual([-1, 0, -1]);
  });

  it("leaves the edges to their ends when kosmeo hid a node type, or nothing", async () => {
    hidden.value = { kind: "node", type: "City", score: 1, hiddenNodes: 1, candidates: [] };
    const types = ["Person", "City", "KNOWS"];
    let done = await run(request({ hide: "auto", types, nodeType: Uint32Array.of(0, 1, 0), edgeType: Uint32Array.of(2, 2, 2) }));
    expect(done.layers!.edgeLayer).toBeUndefined();
    hidden.value = null;
    done = await run(request({ hide: "auto", types, nodeType: Uint32Array.of(0, 1, 0), edgeType: Uint32Array.of(2, 2, 2) }));
    expect(done.layers!.hidden).toBeNull();
    expect(done.layers!.edgeLayer).toBeUndefined();
  });

  it("with hiddenTypes: the edges of every hidden relationship type, beside a hidden node type, and the scored candidates", async () => {
    const candidates = [
      { kind: "edge", type: "KNOWS", score: 1.1, hiddenNodes: 0 },
      { kind: "node", type: "City", score: 0.8, hiddenNodes: 1 },
    ];
    hidden.value = { kind: "node", type: "City", score: 0.8, hiddenNodes: 1, candidates };
    more.value = { hiddenTypes: [candidates[1], candidates[0]], hideCandidates: candidates };
    const types = ["Person", "City", "KNOWS", "LIVES_IN"];
    const done = await run(request({ hide: { node: "City", edge: "KNOWS" }, types, nodeType: Uint32Array.of(0, 1, 0), edgeType: Uint32Array.of(2, 3, 2) }));
    expect([...done.layers!.edgeLayer!]).toEqual([-1, 0, -1]);
    expect(done.layers!.hideCandidates).toEqual(candidates);
  });

  it("says which preset drew the layout when kosmeo routed it to another, and nothing when it drew the one asked for", async () => {
    more.value = { drawnAs: "classic", drawnReason: "energy presets from 1,000 nodes are drawn as classic" };
    let done = await run(request({ preset: "kosmeo", hide: "auto", types: [""], nodeType: new Uint32Array(3), edgeType: new Uint32Array(3) }));
    expect(done.drawn).toEqual({ as: "classic", reason: "energy presets from 1,000 nodes are drawn as classic" });
    more.value = { drawnAs: "classic", drawnReason: "" };
    done = await run(request({ preset: "classic", hide: "auto", types: [""], nodeType: new Uint32Array(3), edgeType: new Uint32Array(3) }));
    expect(done.drawn).toBeUndefined();
  });
});

describe("how a run went", () => {
  const update = { positions: new Float32Array(), done: true };

  it("says the preset that drew it, the device and kosmeo's reason for it", () => {
    const chosen = { device: "gpu", deviceReason: "speed", engine: "force", budget: null };
    expect(ranOf({ ...update, chosen }, "kosmeo")).toEqual({ preset: "kosmeo", device: "gpu", deviceReason: "speed", cut: false });
    expect(ranOf({ ...update, chosen, drawn: { as: "classic", reason: "routed" } }, "kosmeo").preset).toBe("classic");
  });

  it("is cut by the time limit and by an energy run's budget, never by a force level that used its allowance", () => {
    const cut = (engine: string) => ranOf({ ...update, chosen: { engine, budget: { cut: true } } }, "classic").cut;
    expect(cut("energy")).toBe(true);
    expect(cut("force")).toBe(false);
    expect(ranOf({ ...update, stopped: { early: true, fraction: 0.2 } }, "classic").cut).toBe(true);
  });
});

describe("the app's own kosmeo options", () => {
  it("are set last: the app's value wins over the view's", async () => {
    await messages(request({ preset: "classic", options: { preset: "stress", measures: true, leafStacking: "off" } }));
    expect(given.value).toMatchObject({ preset: "stress", measures: true, leafStacking: "off" });
  });

  it("tuning and restarts go to kosmeo as the app sets them", async () => {
    await messages(request({ options: { tuning: { dragHops: 2, dragCap: 50 }, restarts: 4 } }));
    expect(given.value).toMatchObject({ tuning: { dragHops: 2, dragCap: 50 }, restarts: 4 });
  });

  it("place new for an expansion goes to kosmeo as asked", async () => {
    await messages(request({ place: "new" }));
    expect(given.value).toMatchObject({ place: "new" });
  });

  it("an option this kosmeo build lacks is refused, so the layout falls back where it shows", async () => {
    const sent = await messages(request({ options: { noSuchOption: 1 } }));
    expect(sent.find((m) => "error" in m)).toEqual({ error: "this kosmeo build has no noSuchOption option" });
  });
});

describe("live drag in the engine worker", () => {
  afterEach(() => vi.restoreAllMocks());

  // A layout that drags: done after one step, reopened by a drag or unpin for 3 more, each call said
  const calls = { value: [] as string[] };
  class Dragging extends Layout {
    canDrag = true;
    left = 0;
    step() {
      calls.value.push("step");
      return this.left === 0 || --this.left === 0;
    }
    drag(node: number, x: number, y: number) {
      calls.value.push(`drag ${node} ${x} ${y}`);
      this.left = 3;
    }
    release(node: number, unpin?: boolean) {
      calls.value.push(`release ${node} ${unpin}`);
      if (unpin) this.left = 3;
    }
    free() {
      calls.value.push("free");
    }
  }
  const send = (data: unknown) => (self.onmessage as unknown as (e: { data: unknown }) => Promise<void>)({ data });

  it("says the layout drags, keeps it once done, and relaxes it after a drag to a last frame that is settled", async () => {
    calls.value = [];
    const sent: Record<string, unknown>[] = [];
    vi.spyOn(self, "postMessage").mockImplementation((message: unknown) => void sent.push(message as Record<string, unknown>));
    serve(async () => {}, Dragging as never, Options as never, "wasm");
    await send(request({}));
    expect(sent.filter((m) => !("ready" in m))[0]).toEqual({ canDrag: true });
    expect(sent.at(-1)).toMatchObject({ done: true });
    expect(calls.value).not.toContain("free");
    sent.length = 0;
    await send({ drag: 1, x: 5, y: 6 });
    expect(calls.value.filter((c) => c !== "step")).toEqual(["drag 1 5 6"]);
    expect(sent.at(-1)).toMatchObject({ done: false, settled: true });
    // A release keeps the pin and moves nothing; an unpin relaxes again
    sent.length = 0;
    await send({ release: 1, unpin: false });
    expect(sent).toEqual([]);
    await send({ release: 1, unpin: true });
    expect(sent.at(-1)).toMatchObject({ settled: true });
    // The next request frees the kept layout
    await send(request({}));
    expect(calls.value.filter((c) => c === "free")).toHaveLength(1);
  });

  it("frees a layout that doesn't drag once done, and a drag to it does nothing", async () => {
    calls.value = [];
    class Still extends Dragging {
      canDrag = false;
    }
    const sent: Record<string, unknown>[] = [];
    vi.spyOn(self, "postMessage").mockImplementation((message: unknown) => void sent.push(message as Record<string, unknown>));
    serve(async () => {}, Still as never, Options as never, "wasm");
    await send(request({}));
    expect(sent.filter((m) => !("ready" in m))[0]).toEqual({ canDrag: false });
    expect(calls.value).toContain("free");
    sent.length = 0;
    await send({ drag: 1, x: 5, y: 6 });
    expect(sent).toEqual([]);
  });
});

describe("the end of a run", () => {
  afterEach(() => vi.restoreAllMocks());

  it("says it finishes before kosmeo's finish and result, which the time limit does not bound", async () => {
    const order: string[] = [];
    // Never done: the time limit (0 here) ends it
    class Endless extends Layout {
      step() {
        order.push("step");
        return false;
      }
      finish() {
        order.push("finish");
      }
      result() {
        order.push("result");
        return super.result();
      }
    }
    vi.spyOn(self, "postMessage").mockImplementation((message: unknown) => {
      const m = message as Record<string, unknown>;
      if ("finishing" in m) order.push("finishing");
      if (m.done) order.push("done");
    });
    serve(async () => {}, Endless as never, Options as never, "wasm");
    await (self.onmessage as unknown as (e: { data: EngineRequest }) => Promise<void>)({ data: request({ capMs: 0 }) });
    expect(order).toEqual(["finishing", "finish", "result", "done"]);
  });

  it("says it finishes also when kosmeo ends the run itself, before its result", async () => {
    const order: string[] = [];
    // Done at its first step: no finish(), only the result
    class Done extends Layout {
      finish() {
        order.push("finish");
      }
      result() {
        order.push("result");
        return super.result();
      }
    }
    vi.spyOn(self, "postMessage").mockImplementation((message: unknown) => {
      const m = message as Record<string, unknown>;
      if ("finishing" in m) order.push("finishing");
      if (m.done) order.push("done");
    });
    serve(async () => {}, Done as never, Options as never, "wasm");
    await (self.onmessage as unknown as (e: { data: EngineRequest }) => Promise<void>)({ data: request({}) });
    expect(order).toEqual(["finishing", "result", "done"]);
  });
});
