import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { MainThreadEngine } from "../../src/graph/engine-main.js";
import { serve, type EngineControl, type EngineRequest } from "../../src/graph/engine-run.js";

// A run of 3 levels: iterations 1 to 4, 5 to 11 and 12 to 19, done at the 20th. The GPU stand-in runs a level from its
// start, 2 iterations a slice; `inSlice` happens while one is under way
const fake = vi.hoisted(() => ({
  clock: 0,
  steps: 0,
  // What ran: "cpu" per step, "gpu" per slice
  ran: [] as string[],
  onGpu: false,
  gpu: true,
  refusal: null as Error | null,
  // Holds the GPU's opening until it resolves
  opening: null as Promise<void> | null,
  asked: [] as unknown[],
  inSlice: null as null | (() => void),
  drags: [] as number[][],
  finishedAt: null as number | null,
  freed: 0,
  // Energy moves before the levels, and how many each step asked for, in that phase and after it
  energy: 0,
  asks: { energy: [] as number[], after: [] as number[] },
  given: {} as Record<string, unknown>,
}));
const ENDS = [4, 11, 19];
const DONE_AT = 20;
const levelAt = (steps: number) => (steps < 4 ? 0 : steps < 11 ? 1 : 2);

class Options {
  free() {
    fake.given = { ...(this as unknown as Record<string, unknown>) };
  }
}
for (const name of ["measures", "device", "preset"]) Object.defineProperty(Options.prototype, name, { value: undefined, writable: true });
class Layout {
  gone = false;
  nodes: number;
  constructor(nodes: number) {
    this.nodes = nodes;
  }
  canDrag = true;
  engine = fake.energy > 0 ? "energy" : "force";
  givesLevels = true;
  private live() {
    if (this.gone) throw new Error("null pointer passed to rust");
  }
  step(n: number) {
    this.live();
    // The energy phase ends its last step itself, as kosmeo's does
    fake.asks[fake.energy > 0 ? "energy" : "after"].push(n);
    if (fake.energy > 0) {
      fake.energy = Math.max(0, fake.energy - n);
      return false;
    }
    fake.ran.push("cpu");
    return (fake.steps += n) >= DONE_AT;
  }
  progress() {
    this.live();
    return { fraction: fake.steps / DONE_AT, iterations: fake.steps, expectedIterations: DONE_AT, level: levelAt(fake.steps), levels: fake.energy > 0 ? 1 : 3 };
  }
  positions() {
    this.live();
    return new Float32Array(6);
  }
  drag(...at: number[]) {
    fake.drags.push(at);
  }
  finish() {
    fake.finishedAt = fake.steps;
  }
  result() {
    this.live();
    const stopped = fake.finishedAt === null ? null : { early: true, fraction: fake.finishedAt / DONE_AT };
    return { positions: new Float32Array(2 * this.nodes), chosen: { stopped, device: fake.onGpu ? "gpu" : "cpu" }, free() {} };
  }
  free() {
    this.gone = true;
    fake.freed++;
  }
}
vi.mock("kosmeo", () => ({ default: async () => {}, backend: () => "wasm", Options, Layout }));
vi.mock("kosmeo/gpu", () => ({
  gpuLevels: async (layout: Layout, ...asked: unknown[]) => {
    fake.asked = asked;
    const { refusal } = fake;
    await fake.opening;
    if (refusal) throw refusal;
    return {
      opening: false,
      async level(next: () => string) {
        // Level 0 is too small for it, and a level starts there or not at all
        if (!fake.gpu || (fake.steps !== 4 && fake.steps !== 11)) return false;
        const end = ENDS[levelAt(fake.steps)];
        for (;;) {
          fake.inSlice?.();
          await Promise.resolve();
          fake.ran.push("gpu");
          fake.steps = Math.min(end, fake.steps + 2);
          fake.clock += 20;
          layout.progress();
          fake.onGpu = true;
          if (fake.steps === end) return true;
          const then = next();
          if (then !== "go") return then === "hand back";
        }
      },
    };
  },
}));

const request = (more: Partial<EngineRequest> = {}): EngineRequest => ({
  nodeCount: 3,
  edges: new Uint32Array([0, 1, 1, 2]),
  preset: "classic",
  seed: 7,
  size: new Float32Array(3),
  captions: null,
  edgeLength: 55,
  frame: null,
  previous: null,
  pinned: null,
  anchor: null,
  capMs: 60_000,
  progress: true,
  progressMs: 0,
  ...more,
});

type Message = Record<string, unknown>;
interface Host {
  said: Message[];
  send(data: EngineRequest | EngineControl): Promise<void>;
}
/** The worker's serve loop. */
function worker(): Host {
  const said: Message[] = [];
  const scope = { onmessage: null as ((e: { data: unknown }) => Promise<void>) | null, postMessage: (m: Message) => void said.push(m) };
  vi.stubGlobal("self", scope);
  serve(async () => {}, Layout as never, Options as never, "wasm");
  return { said, send: (data) => scope.onmessage!({ data }) };
}
/** The main thread's stand-in. */
function mainThread(): Host {
  const said: Message[] = [];
  const engine = new MainThreadEngine();
  let over = () => {};
  engine.onmessage = ({ data }) => {
    said.push(data as Message);
    if (("done" in data && data.done) || "error" in data) over();
  };
  return {
    said,
    send: (data) =>
      new Promise((resolve) => {
        over = "nodeCount" in data ? resolve : over;
        engine.postMessage(data);
        if (!("nodeCount" in data)) resolve();
      }),
  };
}

beforeEach(() => {
  vi.spyOn(performance, "now").mockImplementation(() => fake.clock);
  vi.stubGlobal("scheduler", { yield: () => Promise.resolve() });
});
afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  Object.assign(fake, { clock: 0, steps: 0, ran: [], onGpu: false, gpu: true, refusal: null, opening: null, asked: [], inSlice: null, drags: [], finishedAt: null, freed: 0, energy: 0, asks: { energy: [], after: [] }, given: {} });
});
const count = (what: string) => fake.ran.filter((r) => r === what).length;

for (const [where, open, backend] of [
  ["the worker", worker, "gpu"],
  ["the main thread", mainThread, "gpu, main thread"],
] as const) {
  describe(`levels on the GPU, on ${where}`, () => {
    it("go there from their start, with a frame per level change, and the last message says so", async () => {
      const { said, send } = open();
      await send(request({ options: { device: "auto" } }));
      // Level 0 and the last iteration here, levels 1 (7 iterations) and 2 (8) there
      expect([count("cpu"), count("gpu")]).toEqual([5, 8]);
      expect(fake.asked).toEqual([3, "auto", "classic"]);
      const frames = said.filter((m) => m.done === false);
      const levels = frames.map((m) => m.level);
      expect([...new Set(levels)].filter((level) => level !== 0)).toEqual([1, 2]);
      expect(levels).toEqual([...levels].sort());
      expect(said.at(-1)).toMatchObject({ done: true, converged: true, chosen: { device: "gpu" }, timing: { backend } });
    });

    it("an energy run that refines in levels batches its moves, then steps one iteration at a time", async () => {
      fake.energy = 60;
      const { send } = open();
      await send(request());
      expect(Math.max(...fake.asks.energy)).toBeGreaterThan(1);
      expect(new Set(fake.asks.after)).toEqual(new Set([1]));
      // No step ran into a level: both went there whole
      expect([count("cpu"), count("gpu")]).toEqual([5, 8]);
    });

    it("stay here without one: the same messages but for where it ran", async () => {
      const there = open();
      await there.send(request());
      Object.assign(fake, { clock: 0, steps: 0, ran: [], onGpu: false, gpu: false });
      const here = open();
      await here.send(request());
      expect(count("gpu")).toBe(0);
      const last = here.said.at(-1) as { positions: unknown };
      expect(last.positions).toEqual(there.said.at(-1)!.positions);
      expect(last).toMatchObject({ done: true, converged: true, chosen: { device: "cpu" } });
    });

    it("a drag inside one hands it back, and the run goes on here with the node held", async () => {
      const { said, send } = open();
      let sent = false;
      fake.inSlice = () => {
        if (!sent) void send({ drag: 1, x: 5, y: 6 });
        sent = true;
      };
      await send(request());
      expect(fake.drags).toEqual([[1, 5, 6]]);
      // One slice of level 1 (2 iterations), its other 5 here
      expect(fake.ran.slice(0, 10)).toEqual(["cpu", "cpu", "cpu", "cpu", "gpu", "cpu", "cpu", "cpu", "cpu", "cpu"]);
      expect(said.at(-1)).toMatchObject({ done: true, converged: true });
    });

    it("a refused GPU is one failure with kosmeo's code, the layout freed; kosmeo's Layout never hears of it", async () => {
      fake.refusal = Object.assign(new Error('device "gpu": no WebGPU'), { name: "KosmeoError", code: "Unsupported", detail: { option: "device" } });
      const { said, send } = open();
      await send(request({ options: { device: "gpu", preset: "springs" } }));
      expect(fake.asked).toEqual([3, "gpu", "springs"]);
      expect(fake.given.device).toBe("auto");
      expect(said.filter((m) => "error" in m)).toEqual([{ error: 'device "gpu": no WebGPU', code: "Unsupported", detail: { option: "device" } }]);
      expect(fake.freed).toBe(1);
    });
  });
}

describe("the time limit inside a level on the GPU", () => {
  it("in the worker: the level comes back as it stands and the run finishes there", async () => {
    const { said, send } = worker();
    await send(request({ capMs: 30 }));
    // 4 iterations at no cost, then slices of 20 ms: the second is past the limit
    expect(fake.finishedAt).toBe(8);
    expect(said.at(-1)).toMatchObject({ done: true, converged: false, stopped: { early: true, fraction: 0.4 }, timing: { backend: "gpu" } });
  });

  it("on the main thread: the same, when its timer fires", async () => {
    let fire = () => {};
    vi.stubGlobal("setTimeout", (f: () => void) => ((fire = f), 0));
    const { said, send } = mainThread();
    fake.inSlice = () => fire();
    await send(request({ capMs: 30 }));
    expect(fake.finishedAt).toBe(6);
    expect(said.at(-1)).toMatchObject({ done: true, converged: false, stopped: { early: true, fraction: 0.3 } });
  });
});

describe("a run ended inside a level on the GPU", () => {
  it("in the worker: a newer request drops it, and only the newer one answers", async () => {
    const { said, send } = worker();
    let newer: Promise<void> | undefined;
    fake.inSlice = () => {
      if (newer) return;
      newer = send(request({ progress: false, nodeCount: 2, edges: new Uint32Array([0, 1]), size: new Float32Array(2) }));
      fake.steps = 4;
    };
    await send(request({ progress: false }));
    await newer;
    const done = said.filter((m) => m.done) as { positions: Float32Array }[];
    expect(done.map((m) => m.positions.length)).toEqual([4]);
    expect(said.filter((m) => "error" in m)).toEqual([]);
  });

  for (const [where, open] of [
    ["in the worker", worker],
    ["on the main thread", mainThread],
  ] as const) {
    it(`${where}: a refusal that comes after a newer request isn't the newer one's`, async () => {
      const { said, send } = open();
      let refuse = () => {};
      fake.opening = new Promise((resolve) => (refuse = resolve));
      fake.refusal = new Error("no WebGPU");
      void send(request({ options: { device: "gpu" } }));
      await vi.waitFor(() => expect(fake.asked).toHaveLength(3));
      Object.assign(fake, { opening: null, refusal: null });
      const newer = send(request());
      await vi.waitFor(() => expect(fake.freed).toBe(1));
      refuse();
      await newer;
      await new Promise((resolve) => setTimeout(resolve));
      expect(said.filter((m) => "error" in m)).toEqual([]);
      expect(said.filter((m) => m.done)).toHaveLength(1);
    });
  }

  it("on the main thread: terminate() frees it and nothing more is said", async () => {
    const said: Message[] = [];
    const engine = new MainThreadEngine();
    engine.onmessage = ({ data }) => void said.push(data as Message);
    const ended = new Promise<number>((resolve) => {
      fake.inSlice = () => {
        fake.inSlice = null;
        engine.terminate();
        resolve(said.length);
      };
    });
    engine.postMessage(request());
    const before = await ended;
    await vi.waitFor(() => expect(count("gpu")).toBe(1));
    await Promise.resolve();
    expect(said).toHaveLength(before);
    expect([count("gpu"), fake.freed]).toEqual([1, 1]);
  });
});
