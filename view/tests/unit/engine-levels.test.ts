import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { MainThreadEngine } from "../../src/graph/engine-main.js";
import {
  REPORT_MS,
  serve,
  type EngineFailure,
  type EngineFinishing,
  type EngineReady,
  type EngineRequest,
  type EngineStarted,
  type EngineUpdate,
} from "../../src/graph/engine-run.js";

// A multilevel run of 3 levels: steps 1 to 4 on level 0, 5 to 11 on level 1, 12 to 19 on level 2, done at the 20th. Each
// step(n) call moves a shared clock (read as performance.now) by `cost` per step
const fake = vi.hoisted(() => ({
  steps: 0,
  clock: 0,
  cost: 0,
  engine: "force" as "force" | "energy" | "layered",
  // Each step() call: its batch and the level it began and ended on
  calls: [] as { batch: number; from: number; to: number }[],
  // finish() calls, and the fraction the run was at
  finished: 0,
  stoppedAt: 0,
}));
const DONE_AT = 20;
const levelAt = (steps: number) => (steps < 4 ? 0 : steps < 11 ? 1 : 2);

class Options {
  free() {}
}
for (const name of ["measures"]) Object.defineProperty(Options.prototype, name, { value: undefined, writable: true });
class Layout {
  n: number;
  constructor(nodeCount: number) {
    this.n = nodeCount;
  }
  get engine() {
    return fake.engine;
  }
  step(batch = 1) {
    const from = levelAt(fake.steps);
    fake.steps = Math.min(fake.steps + batch, DONE_AT);
    fake.clock += batch * fake.cost;
    fake.calls.push({ batch, from, to: levelAt(fake.steps) });
    return fake.steps >= DONE_AT;
  }
  progress() {
    return { fraction: fake.steps / DONE_AT, iterations: fake.steps, expectedIterations: DONE_AT, level: levelAt(fake.steps), levels: 3 };
  }
  positions() {
    return new Float32Array(this.n * 2);
  }
  finish() {
    fake.finished++;
    fake.stoppedAt = fake.steps / DONE_AT;
  }
  result() {
    const stopped = fake.finished > 0 ? { early: true, fraction: fake.stoppedAt } : null;
    return { positions: new Float32Array(this.n * 2), chosen: { stopped }, free() {} };
  }
  free() {}
}
vi.mock("kosmeo/asset", () => ({ default: async () => {}, backend: () => "wasm", Options, Layout }));

const request = (progressMs = 0): EngineRequest => ({
  nodeCount: 3,
  edges: new Uint32Array([0, 1, 1, 2]),
  preset: "multilevel",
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
  progressMs,
});

// Each message with the clock when it went out
type Message = (EngineUpdate | EngineFailure | EngineReady | EngineStarted | EngineFinishing) & { at?: number };
const frames = (messages: Message[]) => messages.filter((m): m is EngineUpdate & { at: number } => "positions" in m && !m.done);

/** One run in the worker's serve loop, to its done message. */
async function inWorker(req: EngineRequest): Promise<Message[]> {
  const messages: Message[] = [];
  const scope: { onmessage: ((e: { data: EngineRequest }) => Promise<void>) | null; postMessage(m: Message): void } = {
    onmessage: null,
    postMessage: (m) => void messages.push({ ...m, at: fake.clock }),
  };
  vi.stubGlobal("self", scope);
  serve(async () => {}, Layout as never, Options as never, "wasm");
  await scope.onmessage!({ data: req });
  return messages;
}

/** One run on the main thread, to its done message. */
async function onMainThread(req: EngineRequest): Promise<Message[]> {
  const messages: Message[] = [];
  const engine = new MainThreadEngine();
  const done = new Promise<void>((resolve) => {
    engine.onmessage = ({ data }) => {
      messages.push({ ...data, at: fake.clock });
      if ("done" in data && data.done) resolve();
    };
  });
  engine.postMessage(req);
  await done;
  return messages;
}

beforeEach(() => {
  vi.spyOn(performance, "now").mockImplementation(() => fake.clock);
  vi.stubGlobal("scheduler", { yield: () => Promise.resolve() });
});
afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  fake.steps = 0;
  fake.clock = 0;
  fake.cost = 0;
  fake.engine = "force";
  fake.calls.length = 0;
  fake.finished = 0;
  fake.stoppedAt = 0;
});

for (const [where, run] of [
  ["the worker", inWorker],
  ["the main thread", onMainThread],
] as const) {
  describe(`level frames on ${where}`, () => {
    it("a progress frame carries level and levels, with exactly one frame per level change", async () => {
      // Steps that take no time: past the main thread's first frame (progress at once), the frames are the level changes
      const sent = frames(await run(request()));
      const changes = sent.filter((f, i) => f.level !== (i === 0 ? 0 : sent[i - 1].level));
      expect(changes.map((f) => [f.level, f.levels])).toEqual([
        [1, 3],
        [2, 3],
      ]);
      expect(sent.length - changes.length).toBe(where === "the main thread" ? 1 : 0);
      for (const f of sent) expect(f.levels).toBe(3);
    });

    it("a force engine steps one iteration per call, so no call crosses a level", async () => {
      fake.cost = 3;
      await run(request());
      expect(fake.calls).toHaveLength(DONE_AT);
      for (const call of fake.calls) expect(call.batch).toBe(1);
      expect(fake.calls.filter((c) => c.from !== c.to)).toHaveLength(2);
    });

    it("frames come at most one per progressMs, plus one at each level change", async () => {
      // Steps of 5 ms: a timed frame needs 4 steps since the last frame
      fake.cost = 5;
      const sent = frames(await run(request(REPORT_MS)));
      let level = 0;
      let last = -Infinity;
      let changes = 0;
      for (const f of sent) {
        if (f.level !== level) changes++;
        else expect(f.at - last, `a timed frame at ${f.at}`).toBeGreaterThanOrEqual(REPORT_MS);
        level = f.level!;
        last = f.at;
      }
      expect(changes).toBe(2);
      expect(sent.length).toBeGreaterThan(2);
    });
  });
}

describe("the worker's energy run", () => {
  it("still batches its moves by their cost, as before", async () => {
    fake.engine = "energy";
    fake.cost = 1;
    await inWorker(request());
    // A few steps first, then REPORT_MS of them at 1 ms each
    expect(fake.calls.map((c) => c.batch)).toEqual([10, REPORT_MS]);
  });
});

describe("the layout time limit", () => {
  const last = (messages: Message[]) => messages.find((m): m is EngineUpdate => "done" in m && m.done)!;

  it("in the worker: the run finishes early at the limit, clean, and the last message says how far it got", async () => {
    // Steps of 5 ms against a 20 ms limit: stopped a few steps in
    fake.cost = 5;
    const done = last(await inWorker({ ...request(), capMs: 20 }));
    expect(fake.finished).toBe(1);
    expect(fake.calls.length).toBeLessThan(DONE_AT);
    expect(done.stopped).toEqual({ early: true, fraction: fake.calls.length / DONE_AT });
    expect(done.converged).toBe(false);
  });

  it("on the main thread: the same, once the limit's timer fires", async () => {
    // The limit's timer fires at once: the run is stopped before its first step
    vi.stubGlobal("setTimeout", (fire: () => void) => (fire(), 0));
    const done = last(await onMainThread({ ...request(), capMs: 20 }));
    expect(fake.finished).toBe(1);
    expect(done.stopped).toEqual({ early: true, fraction: 0 });
  });

  for (const [where, run] of [
    ["the worker", inWorker],
    ["the main thread", onMainThread],
  ] as const) {
    it(`without a limit, on ${where}: the run goes to its end, never finished early, and says it was not stopped`, async () => {
      fake.cost = 5;
      const timers = vi.spyOn(globalThis, "setTimeout");
      const done = last(await run({ ...request(), capMs: Infinity }));
      expect(fake.calls).toHaveLength(DONE_AT);
      expect(fake.finished).toBe(0);
      expect(done.stopped).toBeNull();
      expect(done.converged).toBe(true);
      expect(timers.mock.calls.filter(([, ms]) => ms === Infinity)).toEqual([]);
    });
  }
});
