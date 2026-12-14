// Runs a level of `classic` or `multilevel`, or the descent of `stress`, on the GPU: takes the words of `Layout.takeLevel()`, gives those of `giveLevel()`, the same
// bytes the CPU would have. Whatever goes wrong (no WebGPU, a limit, a kernel's flag, a lost device) is a null: the
// level then runs on the CPU. No DOM, so it runs in a Worker too.
import { AT, type Axes, DEEP, GLOBALS, GROUP, kernels, WORDS } from "./kernels.js";

/** What a slice shows: the positions, every iteration's units so far (two words each, as `levelFrame` takes them). */
interface Slice {
  positions: Int32Array;
  costs: Uint32Array;
  iterations: number;
}

/** Called after each slice but the last: go on, hand the level back as it stands, or give it up. */
interface Hooks {
  /** The whole level in so many submits, the last one timed on the GPU, or all by the clock where it has none. */
  timed?: number;
  onSlice?: (slice: Slice) => "go" | "hand back" | "drop" | Promise<"go" | "hand back" | "drop">;
}

/** The time a slice aims for: short enough for a smooth page, long enough that reading it back costs little. */
const SLICE_MS = 30;
/** The iterations of a level's first slice; one alone under a theta below 0.25, where each is heavy. */
const FIRST = 4, HEAVY = 64;

/** How deep a tree the kernels first build, and how deep one gets at most: half a position unit a side. */
const DEPTHS = [16, 30];
/** Where a job's constants start, and where they hold the iterations the level may run. */
const CONSTANTS = 5;
const CAP = 15;
/** The kernels a plain level has no use for, compiled when a level first needs them. */
const LATER = /Any$|^spring|^cool$|^pull$|^part$/;
/** The batches of a descent's first slice. */
const BATCHES = 64;

/** The jobs that share kernels: levels of `classic` without options, with any, and of `multilevel`; `stress`'s descent. */
type Kind = "plain" | "options" | "spring" | "descent";

/**
 * A level on a grid of 16 by 16 nodes with a known end: its constants, a node's three words, and the hash of its
 * positions in 2D and in 3D.
 */
interface Check {
  constants: number[];
  weighted?: boolean;
  node: (v: number, degree: number) => number[];
  hash: [number, number];
}

/** Of a descent only the hash: `descent` is its job. */
type DescentCheck = Pick<Check, "hash">;

// Both weighted
function option(flags: number, separation: number, gravity: number, hash: [number, number]): Check {
  return {
    constants: [
      flags, 230, separation, 25, 3, 23, 16, 24, 30, 4294967295, 16, 72733, 8, 92328, 15, 8, 0, 0, 10013, 0, 596022476, 0, 58617, 0, 650, 0,
      69298, 0, 369314, 0, 4294967295, 4294967295,
    ],
    weighted: true,
    node: (v) => [1, 2_560, gravity].map((by) => by * (65_514 + ((v * 37) % 100) * 4_300)),
    hash,
  };
}

/**
 * What a GPU has to get right before it runs a kind of level, the plain one before it runs any. The constants and hashes
 * are the CPU's, held by tests in kosmeo-multilevel's fixed.rs and fixed_spring.rs and kosmeo-energy's sgd.rs.
 */
const CHECKS: Record<Exclude<Kind, "descent">, Check[]> & { descent: DescentCheck[] } = {
  descent: [{ hash: [3902947235, 3408947129] }],
  plain: [
    {
      constants: [
        1, 230, 0, 17, 3, 16, 4, 8, 16, 0, 0, 65536, 16, 65536, 16, 8, 0, 0, 10013, 0, 52429, 0, 58617, 0, 65536, 0, 65536, 0, 65536, 0,
        4294967295, 4294967295,
      ],
      node: (_, degree) => [16, 2_560, 3_276.8].map((by) => Math.round(by * (1 + degree))),
      hash: [3213434358, 1184814635],
    },
  ],
  // Fast motion with part LinLog, then smooth motion with constant gravity
  options: [option(1, 32768, 650, [2720384023, 1361841267]), option(2, 0, 115, [717139881, 2424769973])],
  spring: [
    {
      constants: [4, 179, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 40, 0, 0, 2147483648, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4294967295, 4294967295],
      node: () => [1, 13_107, 80_530_637],
      hash: [3936277002, 3892725280],
    },
  ],
};

/** The level a check runs, on `side` by `side` nodes spread over so many axes. */
function grid({ constants, weighted, node }: Check, side: number, axes: Axes): Uint32Array {
  const n = side * side;
  const offsets = [0], neighbours: number[] = [], pulls: number[] = [], nodes: number[] = [], start: number[] = [];
  for (let v = 0; v < n; v++) {
    const x = v % side, around = [x + 1 < side && v + 1, v + side < n && v + side, x > 0 && v - 1, v >= side && v - side];
    for (const u of around) {
      if (u === false) continue;
      neighbours.push(u);
      if (weighted) pulls.push(150_000 + ((31 * v + 17 * u) % 100) * 290_000);
    }
    offsets.push(neighbours.length);
    nodes.push(...node(v, offsets[v + 1] - offsets[v]));
    for (const by of [1_667, 2_741, 3_559].slice(0, axes)) start.push(((v * by) % 4_093 - 2_046) * 97);
  }
  const head = [n, neighbours.length, pulls.length, constants.length, axes];
  return new Uint32Array([...head, ...constants, ...offsets, ...neighbours, ...pulls, ...nodes, ...start]);
}

/**
 * The descent its check runs: 3 rounds over the 16 by 16 grid's edges, in 4 batches, 3 pivots and every second pair of a
 * column's nodes, as leaves two hops apart. Nodes 4 and 5 start on one spot, and some have no path to a pivot.
 */
function descent(axes: Axes): Uint32Array {
  const n = 256, pivots = [0, 101, 255], row = 31, all = Array.from({ length: n }, (_, v) => v);
  const hops = pivots.flatMap((p) => all.map((v) => (v % 50 === 49 ? 0xffff : Math.abs((v % 16) - (p % 16)) + Math.abs((v >> 4) - (p >> 4)))));
  const distances = hops.filter((_, i) => i % 2 === 0).map((h, i) => h | (hops[2 * i + 1] << 16));
  const lists = [
    ...[0, 1].map((odd) => all.filter((v) => v % 16 < 15 && v % 2 === odd).map((v) => [v, v + 1, 0])),
    ...[0, 1].map((odd) => all.filter((v) => v < 240 && (v >> 4) % 2 === odd).map((v) => [v, v + 16, 0])),
    all.filter((v) => (v >> 4) % 4 < 2).map((v) => [v, v + 32, 1 + (v % 2)]),
  ];
  const batches: number[] = [], shares: number[] = [];
  for (let round = 0; round < 3; round++) {
    const base = shares.length;
    for (let p = 0; p < 3; p++) for (let h = 0; h < row; h++) shares.push(Math.floor(((p + 1) * 65_536) / Math.max(h * h, p + 1)) >> round);
    shares.push(32_768 >> round, 9_000 >> round, 30_000 >> round);
    let first = 0;
    lists.forEach((list, i) => {
      if (i < 3) batches.push(0, i, n, base + i * row, round);
      batches.push(1, first, list.length, base + 3 * row, round);
      first += list.length;
    });
  }
  const spots = all.map((v) => [1_667, 2_741, 3_559].slice(0, axes).map((by) => (((v === 5 ? 4 : v) * by) % 4_093 - 2_046) * 97));
  const pairs = lists.flat(2), head = [n, batches.length / 5, pairs.length / 3, shares.length, axes + 8, 60_000, 3];
  return new Uint32Array([...head, ...batches, ...pivots, ...distances, ...pairs, ...shares, ...spots.flat()]);
}

/** How many axes a job has. */
function axesOf(job: Uint32Array): Axes {
  return (job[4] & 7) as Axes;
}

/** The pair steps in a batch of a descent, on average; any number for a level, whose dispatches are as large as it is. */
export function perBatch(job: Uint32Array): number {
  if (kindOf(job) !== "descent") return Infinity;
  let steps = 0;
  for (let i = 0; i < job[1]; i++) steps += job[9 + 5 * i];
  return steps / job[1];
}

/** The kind of a job: a plain level has gravity that grows, fast motion, linear attraction and no weights. */
function kindOf(job: Uint32Array): Kind {
  if (job[4] & 8) return "descent";
  const c = job.subarray(CONSTANTS);
  if (c[0] & 4) return "spring";
  const plain = job[2] === 0 && c[0] === 1 && c[2] === 0 && c[10] === 0 && [16, 4, 8, 16].every((bits, i) => c[5 + i] === bits);
  return plain ? "plain" : "options";
}

/** The kernels' flag a level failed with. */
class Flag extends Error {
  flag: number;
  constructor(flag: number) {
    super(`flag ${flag}`);
    this.flag = flag;
  }
}

class Gpu {
  /** The adapter's name, for a report. */
  readonly adapter: string;
  /** Why the last `run` gave null. */
  failed: string | undefined;
  #device: GPUDevice;
  #pipelines = new Map<string, Promise<GPUComputePipeline>>();
  #layout: GPUBindGroupLayout | undefined;
  #lost = false;
  /** The milliseconds `timed` asks for. */
  #took = 0;
  #checked = new Map<string, Promise<boolean>>();
  /** The checks that are through. */
  #ready = new Set<string>();
  /** Resolves when the device is lost or given up. */
  readonly lost: Promise<unknown>;

  constructor(adapter: string, device: GPUDevice) {
    this.adapter = adapter;
    this.#device = device;
    this.lost = device.lost.then(() => (this.#lost = true));
  }

  /** Whether this GPU gives the CPU's bytes for a kind of level of so many axes, found out once. */
  check(kind: Kind, axes: Axes): Promise<boolean> {
    let checked = this.#checked.get(kind + axes);
    if (!checked) {
      checked = Promise.all(CHECKS[kind].map((check) => this.#passes(check, axes))).then((ok) => ok.every(Boolean));
      checked.then(() => this.#ready.add(kind + axes));
      this.#checked.set(kind + axes, checked);
    }
    return checked;
  }

  /** True when the kernels of `job`'s kind are compiled and checked; if not, starts on them and resolves once they are. */
  ready(job: Uint32Array): true | Promise<unknown> {
    const kind = kindOf(job), axes = axesOf(job), checked = this.check(kind, axes);
    return this.#ready.has(kind + axes) || checked;
  }

  async #passes(check: Check | DescentCheck, axes: Axes): Promise<boolean> {
    const back = await this.#tried("node" in check ? grid(check, 16, axes) : descent(axes), {});
    const hash = back?.subarray(back.length - axes * 16 * 16).reduce((h, x) => Math.imul(h ^ x, 0x01000193) >>> 0, 0x811c9dc5);
    return hash === check.hash[axes - 2];
  }

  /**
   * Works until an iteration on 4,096 nodes takes at most `most` milliseconds: a GPU idle for a few seconds has a
   * fraction of its speed for the first 0.2 s of work. False when that hasn't done it, undefined when the work
   * failed and says nothing about the speed.
   */
  async wake(most: number): Promise<boolean | undefined> {
    const [plain] = CHECKS.plain;
    // Queued at once, as a gap between them while the page is busy lets the GPU sleep on
    for (const submits of [1, 8, 8]) {
      const job = grid({ ...plain, constants: plain.constants.with(CAP, submits * 16) }, 64, 2);
      if (!(await this.#tried(job, { timed: submits }))) return undefined;
      if (this.#took <= most * 16) return true;
      // No sleeping GPU but a software one, which would be at it for seconds
      if (this.#took > 30 * 16) return false;
    }
    return false;
  }

  /** A kernel, compiled once. */
  pipeline(name: string, axes: Axes): Promise<GPUComputePipeline> {
    const label = `${name} ${axes}D`;
    let made = this.#pipelines.get(label);
    if (!made) {
      const module = this.#device.createShaderModule({ code: kernels(axes)[name], label });
      const layout = name === "pull" || name === "part" ? this.#device.createPipelineLayout({ bindGroupLayouts: [this.#batch()] }) : "auto";
      made = this.#device.createComputePipelineAsync({ layout, compute: { module, entryPoint: "main" }, label });
      this.#pipelines.set(label, made);
    }
    return made;
  }

  /** Runs the level, or the batches, `job` describes to its end, or as far as `hooks` lets it; null when it has to run on the CPU. */
  async run(job: Uint32Array, hooks: Hooks = {}): Promise<Uint32Array | null> {
    const kind = kindOf(job), axes = axesOf(job);
    if (!(await this.check(kind, axes))) {
      this.failed = `its ${kind} kernels in ${axes}D don't give the CPU's bytes`;
      return null;
    }
    return this.#tried(job, hooks);
  }

  /** `run` without the check. */
  async #tried(job: Uint32Array, hooks: Hooks): Promise<Uint32Array | null> {
    this.failed = undefined;
    for (const depth of DEPTHS) {
      const buffers: GPUBuffer[] = [];
      try {
        return await (kindOf(job) === "descent" ? this.#descend(job, hooks, buffers) : this.#run(job, hooks, buffers, depth));
      } catch (e) {
        this.failed = e instanceof Error ? e.message : String(e);
        // Only a deeper tree is worth another go
        if (!(e instanceof Flag && e.flag & DEEP)) return null;
      } finally {
        for (const buffer of buffers) buffer.destroy();
      }
    }
    return null;
  }

  async #run(job: Uint32Array, hooks: Hooks, buffers: GPUBuffer[], depth: number): Promise<Uint32Array | null> {
    const [n, ends, pulls, constants] = job, axes = job[4] as Axes, sizes = WORDS[axes], kids = 2 ** axes;
    let at = CONSTANTS;
    const take = (length: number): Uint32Array => job.subarray(at, (at += length));
    const c = take(constants), offsets = take(n + 1), neighbours = take(ends), pull = take(pulls);
    const perNode = take(3 * n), start = take(axes * n);
    if (this.#lost) throw new Error("the device is lost");
    if (c[1] > 0xffff) throw new Error("a theta past 255");
    const kind = kindOf(job), spring = kind === "spring";

    const device = this.#device, cells = 4 * n + 1024, cap = c[CAP];
    const { STORAGE, UNIFORM, COPY_SRC, COPY_DST, MAP_READ } = GPUBufferUsage;
    const make = (bytes: number, usage: number): GPUBuffer => {
      const buffer = device.createBuffer({ size: Math.max(16, Math.ceil(bytes / 16) * 16), usage });
      buffers.push(buffer);
      return buffer;
    };
    const storage = (words: number): GPUBuffer => make(4 * words, STORAGE | COPY_SRC | COPY_DST);
    const filled = (data: Uint32Array, usage = STORAGE | COPY_SRC | COPY_DST): GPUBuffer => {
      const buffer = make(data.byteLength, usage);
      device.queue.writeBuffer(buffer, 0, data);
      return buffer;
    };

    const node = new Uint32Array(4 * n), g = new Uint32Array(GLOBALS);
    let mass = 0;
    for (let v = 0; v < n; v++) {
      node.set(perNode.subarray(3 * v, 3 * v + 3), 4 * v);
      mass += perNode[3 * v];
    }
    g.fill(0xffffffff, AT.low, AT.low + axes);
    // A spring level starts at its first step, the last energy past any and the centre of its start; another at speed and
    // efficiency 1, in Q32 and Q16
    if (spring) {
      g.set(c.subarray(18, 20), AT.speed);
      g.fill(0xffffffff, AT.energy, AT.energy + 4);
      const sum = [0, 0, 0].slice(0, axes);
      for (let i = 0; i < axes * n; i++) sum[i % axes] += start[i] | 0;
      g.set(sum.map((x) => Math.floor(x / n)), AT.centre);
    } else {
      g[AT.speed + 1] = 1;
      g[AT.efficiency] = 1 << 16;
    }
    const levels = new Uint32Array(64 * (depth + 1));
    for (let d = 0; d <= depth; d++) levels[64 * d] = d;
    const prm = new Uint32Array([n, depth, cells, ends / 2, mass.toString(2).length, 0, 0, 0, ...c]);
    const plan = this.#plan(n, depth, kind, kids, (c[0] & 2) !== 0);
    // All at once: one after the other, a kind's first level waits for the sum of their times
    const pipelines = new Map(
      await Promise.all([...new Set(plan.map(([kernel]) => kernel))].map(async (kernel) => [kernel, await this.pipeline(kernel, axes)] as const)),
    );

    // A buffer that can't be had, past the device's limits too, only shows in an error scope
    device.pushErrorScope("out-of-memory");
    device.pushErrorScope("validation");
    const b: Record<string, GPUBuffer> = {
      prm: filled(prm, UNIFORM | COPY_DST),
      lv: filled(levels, UNIFORM | COPY_DST),
      g: filled(g),
      pos: filled(start),
      node: filled(node),
      // Every node half a position unit into its rest, in Q16 or Q24
      rest: filled(new Uint32Array(axes * n).fill(spring ? 1 << 15 : 1 << 23)),
      off: filled(offsets),
      nb: filled(neighbours),
      convergence: filled(new Uint32Array(n).fill(1 << 16)),
      costs: storage(2 * cap),
      slot: storage(n),
      cnt: storage(kids * cells),
      kid: storage(kids * cells),
      cells: storage(sizes.cells * cells),
      held: storage(sizes.held * cells),
      walk: storage(sizes.walk * cells),
      bodies: storage(sizes.bodies * n),
      bodyLeaf: storage(n),
      push: storage(2 * axes * n),
      force: storage(2 * axes * n),
      swing: storage(4 * n),
    };
    if (kind === "options") b.pulls = filled(pulls > 0 ? pull : new Uint32Array(ends).fill(1 << 16));
    const groups = new Map<string, GPUBindGroup>();
    const iteration = plan.map(([kernel, count, d]): [GPUComputePipeline, GPUBindGroup, number] => {
      const pipeline = pipelines.get(kernel)!;
      const key = `${kernel} ${d}`;
      let group = groups.get(key);
      if (!group) {
        const entries = [...kernels(axes)[kernel].matchAll(/@binding\((\d+)\) var<[^>]+> (\w+)/g)].map(([, binding, name]) => ({
          binding: Number(binding),
          resource: name === "lv" ? { buffer: b.lv, offset: 256 * d, size: 16 } : { buffer: b[name] },
        }));
        group = device.createBindGroup({ layout: pipeline.getBindGroupLayout(0), entries });
        groups.set(key, group);
      }
      return [pipeline, group, count];
    });
    // Both at once: another run's scopes may open while this one waits
    const [invalid, full] = await Promise.all([device.popErrorScope(), device.popErrorScope()]);
    if (invalid || full) throw new Error((invalid ?? full)!.message);

    // One read per slice: the globals, the positions, then the units of at most `most` iterations
    const most = Math.min(cap, 4096), posAt = 4 * GLOBALS, costsAt = posAt + 4 * axes * n;
    const staging = make(costsAt + 8 * most, MAP_READ | COPY_DST);
    const costs = new Uint32Array(2 * cap);
    let done = 0, ask = hooks.timed ? cap / hooks.timed : c[1] < HEAVY ? 1 : Math.min(FIRST, most);
    const querySet = hooks.timed && device.features.has("timestamp-query") ? device.createQuerySet({ type: "timestamp", count: 2 }) : undefined;
    for (;;) {
      const begun = performance.now();
      let stamps: GPUBuffer | undefined;
      for (let left = hooks.timed ?? 1; left > 0; left--) {
        const encoder = device.createCommandEncoder();
        const pass = encoder.beginComputePass(querySet && { timestampWrites: { querySet, beginningOfPassWriteIndex: 0, endOfPassWriteIndex: 1 } });
        for (let i = 0; i < ask; i++) {
          for (const [pipeline, group, count] of iteration) {
            pass.setPipeline(pipeline);
            pass.setBindGroup(0, group);
            pass.dispatchWorkgroups(count);
          }
        }
        pass.end();
        if (left === 1) {
          encoder.copyBufferToBuffer(b.g, 0, staging, 0, 4 * GLOBALS);
          encoder.copyBufferToBuffer(b.pos, 0, staging, posAt, 4 * axes * n);
          encoder.copyBufferToBuffer(b.costs, 8 * done, staging, costsAt, 8 * Math.min(ask, cap - done));
          stamps = querySet && make(16, GPUBufferUsage.QUERY_RESOLVE | COPY_SRC);
          if (stamps) encoder.resolveQuerySet(querySet!, 0, 2, stamps, 0);
        }
        device.queue.submit([encoder.finish()]);
      }
      const read = await this.#mapped(staging), took = performance.now() - begun;
      staging.unmap();
      if (hooks.timed) {
        const [from, to] = stamps ? new BigUint64Array((await this.#read([stamps], [16], buffers)).buffer) : [0n, 0n];
        // A pair left at 0 or reset in between says nothing: the clock's time then, which is too long if anything
        this.#took = to > from ? Number(to - from) / 1e6 : took / hooks.timed;
        querySet?.destroy();
      }
      const now = read[AT.iterations];
      if (read[AT.error] !== 0) throw new Flag(read[AT.error]);
      if (now <= done || now > done + ask * (hooks.timed ?? 1)) throw new Error("the device ran nothing");
      costs.set(read.subarray(costsAt / 4, costsAt / 4 + 2 * (now - done)), 2 * done);
      done = now;
      const positions = read.subarray(GLOBALS, GLOBALS + axes * n), spent = costs.slice(0, 2 * done);
      const words = (state: boolean): Uint32Array => {
        const out = new Uint32Array(9 + 2 * done + (state ? 4 * axes + 1 : axes) * n);
        // No energy: nothing the package shows reads it
        const total = [AT.speed, AT.speed + 1, AT.efficiency, AT.efficiency + 1].map((i) => read[i]);
        out.set([n, done, read[AT.settled] | (state ? 2 : 0) | (axes << 2), 0, 0, ...total]);
        out.set(spent, 9);
        out.set(positions, 9 + 2 * done);
        return out;
      };
      if (read[AT.done] !== 0) return words(false);
      const shown = { positions: new Int32Array(positions.slice().buffer), costs: spent, iterations: done };
      const next = (await hooks.onSlice?.(shown)) ?? "go";
      if (next === "drop") return null;
      if (next === "hand back") {
        const out = words(true);
        out.set(await this.#read([b.force, b.rest, b.convergence], [8 * axes * n, 4 * axes * n, 4 * n], buffers), 9 + 2 * done + axes * n);
        return out;
      }
      // Towards SLICE_MS, at most twice as many as before
      const by = Math.min(2, SLICE_MS / Math.max(took, 0.1));
      ask = Math.max(1, Math.min(Math.floor(ask * by), most, cap - done));
    }
  }

  /** What the kernels of a descent read: the batch, at an offset set per dispatch, the job and the positions. */
  #batch(): GPUBindGroupLayout {
    const types: GPUBufferBindingLayout[] = [{ type: "uniform", hasDynamicOffset: true }, { type: "read-only-storage" }, { type: "storage" }];
    return (this.#layout ??= this.#device.createBindGroupLayout({
      entries: types.map((buffer, binding) => ({ binding, buffer, visibility: GPUShaderStage.COMPUTE })),
    }));
  }

  /** The batches of a descent, one dispatch each; handed back it needs no state but the positions. */
  async #descend(job: Uint32Array, hooks: Hooks, buffers: GPUBuffer[]): Promise<Uint32Array | null> {
    const [n, batches, pairs, shares, , unit, pivots] = job, axes = axesOf(job), device = this.#device;
    if (this.#lost) throw new Error("the device is lost");
    const pivotsAt = 7 + 5 * batches, distancesAt = pivotsAt + pivots, pairsAt = distancesAt + Math.ceil((pivots * n) / 2);
    const sharesAt = pairsAt + 3 * pairs, startAt = sharesAt + shares, size = 4 * axes * n;
    // A batch every 256 bytes, the least offset every device takes
    const list = new Uint32Array(64 * batches), costs = new Uint32Array(2 * batches);
    for (let i = 0; i < batches; i++) {
      const [kind, first, count, share, round] = job.subarray(7 + 5 * i);
      costs[2 * i] = count;
      const at = kind === 0 ? [distancesAt, first * n, n] : [pairsAt + 3 * first, 0, count];
      list.set([...at, sharesAt + share, round, unit, kind === 0 ? job[pivotsAt + first] : 0], 64 * i);
    }
    const [pull, part] = await Promise.all([this.pipeline("pull", axes), this.pipeline("part", axes)]);
    device.pushErrorScope("out-of-memory");
    device.pushErrorScope("validation");
    const { STORAGE, UNIFORM, COPY_SRC, COPY_DST, MAP_READ } = GPUBufferUsage;
    const filled = (data: Uint32Array, usage: number): GPUBuffer => {
      const buffer = device.createBuffer({ size: data.byteLength, usage: usage | COPY_DST });
      buffers.push(buffer);
      device.queue.writeBuffer(buffer, 0, data);
      return buffer;
    };
    const pos = filled(job.subarray(startAt), STORAGE | COPY_SRC);
    const staging = device.createBuffer({ size, usage: MAP_READ | COPY_DST });
    buffers.push(staging);
    const bound = [{ buffer: filled(list, UNIFORM), size: 32 }, { buffer: filled(job, STORAGE) }, { buffer: pos }];
    const group = device.createBindGroup({ layout: this.#batch(), entries: bound.map((resource, binding) => ({ binding, resource })) });
    const [invalid, full] = await Promise.all([device.popErrorScope(), device.popErrorScope()]);
    if (invalid || full) throw new Error((invalid ?? full)!.message);

    let ask = BATCHES;
    for (let done = 0; ; ) {
      const begun = performance.now(), encoder = device.createCommandEncoder(), pass = encoder.beginComputePass();
      const end = Math.min(done + ask, batches);
      for (; done < end; done++) {
        pass.setPipeline(job[7 + 5 * done] === 0 ? pull : part);
        pass.setBindGroup(0, group, [256 * done]);
        pass.dispatchWorkgroups(Math.ceil(list[64 * done + 2] / GROUP));
      }
      pass.end();
      encoder.copyBufferToBuffer(pos, 0, staging, 0, size);
      device.queue.submit([encoder.finish()]);
      const positions = await this.#mapped(staging), took = performance.now() - begun;
      staging.unmap();
      const spent = costs.slice(0, 2 * done);
      const next = done < batches ? ((await hooks.onSlice?.({ positions: new Int32Array(positions.buffer), costs: spent, iterations: done })) ?? "go") : "hand back";
      if (next === "drop") return null;
      // As a level's words, without a state: the run goes on from any batch
      if (next === "hand back") return new Uint32Array([n, done, axes << 2, 0, 0, 0, 0, 0, 0, ...spent, ...positions]);
      ask = Math.max(1, Math.floor(ask * Math.min(2, SLICE_MS / Math.max(took, 0.1))));
    }
  }

  /** The kernels of one iteration in order: name, workgroups, depth. */
  #plan(n: number, depth: number, kind: Kind, kids: number, smooth: boolean): [string, number, number][] {
    const nodes = Math.ceil(n / GROUP), at = (d: number): number => Math.ceil(Math.min(kids ** d, n) / GROUP);
    const plan: [string, number, number][] = [["bbox", nodes, 0], ["root", 1, 0]];
    for (let d = 0; d <= depth; d++) {
      plan.push(["split", nodes, d]);
      if (d < depth) plan.push(["alloc", at(d), d]);
    }
    for (let d = depth; d >= 0; d--) plan.push(["up", at(d), d]);
    plan.push(["walk", nodes, 0]);
    if (kind === "spring") plan.push(["spring", nodes, 0], ["springMove", nodes, 0], ["cool", 1, 0]);
    else {
      const any = kind === "options" ? "Any" : "";
      plan.push([`force${any}`, nodes, 0]);
      if (!smooth) plan.push(["speed", 1, 0]);
      plan.push([`move${any}`, nodes, 0]);
    }
    plan.push(["length", nodes, 0], ["end", 1, 0]);
    return plan;
  }

  /** Buffers' first `bytes`, one after the other. */
  async #read(from: GPUBuffer[], bytes: number[], buffers: GPUBuffer[]): Promise<Uint32Array> {
    const size = bytes.reduce((a, b) => a + b);
    const to = this.#device.createBuffer({ size, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST });
    buffers.push(to);
    const encoder = this.#device.createCommandEncoder();
    let at = 0;
    from.forEach((buffer, i) => {
      encoder.copyBufferToBuffer(buffer, 0, to, at, bytes[i]);
      at += bytes[i];
    });
    this.#device.queue.submit([encoder.finish()]);
    return this.#mapped(to);
  }

  /** A copy of what `buffer` holds once the GPU has written it. Firefox looks for that only every 100 ms and at a submit. */
  async #mapped(buffer: GPUBuffer): Promise<Uint32Array> {
    const mapped = buffer.mapAsync(GPUMapMode.READ).then(() => true);
    while (!(await Promise.race([mapped, new Promise<void>((resolve) => setTimeout(resolve, 1))]))) this.#device.queue.submit([]);
    return new Uint32Array(buffer.getMappedRange().slice(0));
  }

  /** Gives the device up. */
  destroy(): void {
    this.#device.destroy();
  }
}

/** The GPU with the plain kernels compiled; null where there is none, or none that gives the CPU's bytes. */
export async function openGpu(options: { adapter?: "high-performance" | "low-power" } = {}): Promise<Gpu | null> {
  try {
    const powerPreference = options.adapter ?? "high-performance";
    const adapter = await (globalThis.navigator as Navigator | undefined)?.gpu?.requestAdapter({ powerPreference });
    // The split kernel's nine buffers
    if (!adapter || adapter.limits.maxStorageBuffersPerShaderStage < 9) return null;
    const { maxStorageBufferBindingSize, maxBufferSize } = adapter.limits;
    const device = await adapter.requestDevice({
      requiredLimits: { maxStorageBufferBindingSize, maxBufferSize, maxStorageBuffersPerShaderStage: 9 },
      requiredFeatures: adapter.features.has("timestamp-query") ? ["timestamp-query"] : [],
    });
    const { vendor, architecture, description } = adapter.info;
    const gpu = new Gpu([vendor, architecture, description].filter(Boolean).join(" ") || "unnamed", device);
    await Promise.all(Object.keys(kernels(2)).filter((name) => !LATER.test(name)).map((name) => gpu.pipeline(name, 2)));
    if (await gpu.check("plain", 2)) return gpu;
    gpu.destroy();
  } catch {
    // As without a GPU
  }
  return null;
}

let shared: Promise<Gpu | null> | undefined;

/** The page's GPU, opened once and shared by its runs; opened again after it was lost. */
export function sharedGpu(): Promise<Gpu | null> {
  return (shared ??= openGpu().then((gpu) => {
    gpu?.lost.then(() => (shared = undefined));
    return gpu;
  }));
}
