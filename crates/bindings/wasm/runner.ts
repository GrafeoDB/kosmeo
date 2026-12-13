// The runner of the kosmeo package: runLayout drives a Layout in chunks of the engine's own unit, yields to the event
// loop between slices, posts frames, stops on an AbortSignal and ends early, with a result, on a stop signal. The clock is read here, between chunks; the engine
// reads none, so the final result is the same bytes as a direct create, step to done, result(), whatever the slicing.
// Under `device` "auto" or "gpu" a layout's levels may run on the GPU, to the same bytes: gpu/driver.js, loaded only then.
// No DOM: the same loop runs on the main thread, in a Worker and in Node. Each entry binds it to its own classes
// (build_js.py writes them, and emits this file into the package as runner.js with its types stripped: erasable
// syntax only, so the JavaScript is this file with the types blanked out). The package's public types are in the
// entries' .d.ts, which build_js.py writes.

/** How far a run is, as `Layout.progress()` gives it. */
interface Progress {
  fraction: number;
  iterations: number;
  expectedIterations: number | null;
  level: number;
  levels: number;
}

/** The part of an Options the runner touches: resumeFrom goes in as `previous`, with no pins; "gpu" as unset. */
interface RunnerOptions {
  preset?: string | null;
  device?: string | null;
  previous?: Float32Array | number[] | null;
  pinned?: Uint32Array | number[] | null;
}

/** The part of an entry's Layout the runner drives. */
interface RunnerLayout {
  readonly canDrag: boolean;
  readonly engine: string;
  readonly givesLevels: boolean;
  setDeviceReason(reason: string): void;
  takeLevel(atLeast: number): Uint32Array | undefined;
  levelFrame(positions: Int32Array, costs: Uint32Array): void;
  giveLevel(words: Uint32Array): void;
  step(n: number): boolean;
  finish(): void;
  progress(): Progress;
  positions(): Float32Array;
  result(): unknown;
  drag(node: number, x: number, y: number): void;
  release(node: number, unpin?: boolean): void;
  free(): void;
}

type LayoutClass = new (nodeCount: number, edges: Uint32Array | number[], options: RunnerOptions) => RunnerLayout;

/** The control object a caller passes: the runner fills it in. */
interface Control {
  canDrag?: boolean;
  drag?: (node: number, x: number, y: number) => void;
  release?: (node: number, unpin?: boolean) => void;
}

/** How to run, as `runLayout`'s last argument. */
interface Run {
  sliceMs?: number;
  onFrame?: (frame: { positions: Float32Array; progress: Progress }) => void;
  frameMs?: number;
  frames?: boolean;
  signal?: AbortSignal;
  stop?: AbortSignal;
  resumeFrom?: Float32Array | number[] | null;
  control?: Control;
}

// scheduler.yield is in Chrome and Node 23+, not yet in TypeScript's DOM types
declare const scheduler: { yield?: () => Promise<void> } | undefined;

// The energy engine's chunk is sized from the clock, which never changes the result (any chunking gives the same
// bytes): it starts at one annealing move, doubles up to ENERGY_MOVES while a chunk takes under a quarter of sliceMs,
// and falls back to one move when a chunk runs over sliceMs. So an expensive move (`kosmeo` near 1,000 nodes, 10.6 ms
// each in WASM) runs one per chunk, and cheap ones (`stress`, where one move per step costs 16 % more time than 16)
// are batched. A force engine's chunk is step(1): one iteration, or on a `multilevel` level past 2,048 nodes one part
// of it (at most 2,048 nodes' forces), so its slices stay short at any size.
const ENERGY_MOVES = 16;

// Under `device` "auto", the nodes a graph and a level need for the GPU.
// shortcut: a guess; set it from measured runs before 0.4.0 ships
const AUTO_NODES = 2_000;

type Driver = typeof import("./gpu/driver.js");
type Gpu = NonNullable<Awaited<ReturnType<Driver["sharedGpu"]>>>;

// The GPU an earlier run opened, until it is lost
let open: [Driver, Gpu] | null = null;

// The driver and its GPU; null without WebGPU (nothing is loaded then) or without an adapter that can run the kernels
async function openGpu(): Promise<[Driver, Gpu] | null> {
  if (!(globalThis.navigator as { gpu?: unknown } | undefined)?.gpu) return null;
  try {
    const driver = await import("./gpu/driver.js");
    const gpu = await driver.sharedGpu();
    if (!gpu) return null;
    gpu.lost.then(() => (open = null));
    return (open = [driver, gpu]);
  } catch {
    return null;
  }
}

const noGpu = (preset: string | null | undefined, why: string) =>
  Object.assign(new Error(`device "gpu": ${why}`), {
    name: "KosmeoError",
    code: "Unsupported",
    detail: { option: "device", layout: preset ?? "kosmeo" },
  });

const aborted = () => new DOMException("the layout was aborted", "AbortError");

// Yields to the event loop: scheduler.yield where the host has it, else a MessageChannel message (no timer clamp),
// else setTimeout(0). scheduler.yield comes back before any other task, so `fair` goes without it: a GPU can't open
// under it
function pause(fair: boolean): Promise<void> {
  if (!fair && typeof scheduler !== "undefined" && typeof scheduler.yield === "function") return scheduler.yield();
  if (typeof MessageChannel === "function") {
    return new Promise<void>((resolve) => {
      const { port1, port2 } = new MessageChannel();
      port1.onmessage = () => {
        // Closed after use: an open port keeps Node's event loop alive
        port1.close();
        resolve();
      };
      port2.postMessage(null);
    });
  }
  return new Promise<void>((resolve) => setTimeout(resolve, 0));
}

// A Layout with resumeFrom as its `previous` and no pins, and without the `device` "gpu" it would refuse. The
// constructor copies the options, so they are set on the caller's object only for the call and put back after it: the
// caller's Options ends as it came.
function create(
  Layout: LayoutClass,
  nodeCount: number,
  edges: Uint32Array | number[],
  options: RunnerOptions,
  resumeFrom: Float32Array | number[] | null | undefined,
): RunnerLayout {
  const onGpu = options?.device === "gpu";
  if (resumeFrom == null && !onGpu) return new Layout(nodeCount, edges, options);
  const { previous, pinned, device } = options;
  try {
    if (resumeFrom != null) {
      options.previous = resumeFrom;
      options.pinned = undefined;
    }
    if (onGpu) options.device = undefined;
    return new Layout(nodeCount, edges, options);
  } finally {
    options.previous = previous;
    options.pinned = pinned;
    options.device = device;
  }
}

/**
 * runLayout bound to `classes()`, which returns the entry's Layout class (or throws when it isn't loaded yet).
 * The run is freed on done, abort and error; the LayoutResult it resolves to is the caller's to free, as with the
 * direct API.
 */
export function runner(classes: () => LayoutClass) {
  return async function runLayout(
    nodeCount: number,
    edges: Uint32Array | number[],
    options: RunnerOptions,
    run: Run = {},
  ): Promise<unknown> {
    const { sliceMs = 6, onFrame, frameMs = 100, frames = true, signal, stop, resumeFrom, control } = run;
    // NaN or Infinity would never yield, so nothing outside the loop, an abort included, would get a turn
    if (!Number.isFinite(sliceMs)) {
      throw Object.assign(new Error(`invalid option sliceMs: expected a finite number, got ${sliceMs}`), {
        name: "KosmeoError",
        code: "InvalidOption",
        detail: { option: "sliceMs", expected: "finite number" },
      });
    }
    if (signal?.aborted) throw aborted();
    const layout = create(classes(), nodeCount, edges, options, resumeFrom);
    // Read here: the caller may free them once this function waits
    const { preset, device } = options;
    let over = false;
    try {
      // Set by a drag: the level comes back, as nodes are held here
      let moved = false;
      // A drag lands between chunks: from onFrame, or from the caller's handlers while the loop awaits pause(); inside
      // the try, so a control that refuses the fields still frees the run
      if (control) {
        control.canDrag = layout.canDrag;
        control.drag = (node, x, y) => {
          layout.drag(node, x, y);
          moved = true;
        };
        control.release = (node, unpin) => layout.release(node, unpin);
      }
      const asked = device === "gpu";
      const atLeast = asked ? 0 : AUTO_NODES;
      let gpu: [Driver, Gpu] | null = null;
      let opening = false;
      if (asked) {
        if (!layout.givesLevels) throw noGpu(preset, "this layout doesn't run on the GPU");
        gpu = open ?? (await openGpu());
        if (!gpu) throw noGpu(preset, "no WebGPU adapter here that runs kosmeo");
        if (signal?.aborted) throw aborted();
        layout.setDeviceReason("asked");
      } else if (device !== "cpu" && layout.givesLevels) {
        layout.setDeviceReason(nodeCount < atLeast ? "size" : "speed");
        if (nodeCount >= atLeast) {
          gpu = open;
          // The run starts here while it opens: the levels from then on go there
          if (!gpu) {
            opening = true;
            openGpu().then((opened) => {
              if (over) return;
              opening = false;
              gpu = opened;
              if (!opened) layout.setDeviceReason("unavailable");
            });
          }
        }
      }
      const energy = layout.engine === "energy";
      let chunk = 1;
      const framing = frames && typeof onFrame === "function";
      let level = framing ? layout.progress().level : 0;
      let lastFrame = -Infinity;
      const show = () => {
        if (!framing) return;
        const progress = layout.progress();
        if (progress.level !== level || performance.now() - lastFrame >= frameMs) {
          level = progress.level;
          onFrame({ positions: layout.positions(), progress });
          // Read after the callback, so the next frame comes at least frameMs after this one returned
          lastFrame = performance.now();
        }
      };
      let slice = performance.now();
      // A layout placed at create is done at its first step: no loop, no frame
      for (;;) {
        // A stop ends the run where it stands: finish() takes its last scale step, and result() is the clean layout
        if (stop?.aborted) {
          layout.finish();
          break;
        }
        if (gpu) {
          const [driver, on]: [Driver, Gpu] = gpu;
          moved = false;
          const ran = await driver.levelOnGpu(layout, on, atLeast, () => {
            if (signal?.aborted) return "drop";
            show();
            return moved || stop?.aborted ? "hand back" : "go";
          });
          if (signal?.aborted) throw aborted();
          if (ran !== null) slice = performance.now();
          if (ran) {
            show();
            // The next level starts at once: a step would start it here
            continue;
          }
          // A level it couldn't run, a lost device: the rest runs here
          if (ran === false) {
            gpu = null;
            layout.setDeviceReason("unavailable");
          }
        }
        const began = performance.now();
        if (layout.step(chunk)) break;
        if (energy) {
          const took = performance.now() - began;
          // Past the energy phase of a run that gives levels, a step of one iteration starts no level on its way
          if (took > sliceMs || (layout.givesLevels && layout.progress().levels > 1)) chunk = 1;
          else if (took < sliceMs / 4) chunk = Math.min(chunk * 2, ENERGY_MOVES);
        }
        show();
        if (signal?.aborted) throw aborted();
        if (performance.now() - slice >= sliceMs) {
          await pause(opening);
          if (signal?.aborted) throw aborted();
          slice = performance.now();
        }
      }
      return layout.result();
    } finally {
      over = true;
      const closed = () => {
        throw Object.assign(new Error("the run is over: drag a finished layout with a Layout of your own"), {
          name: "KosmeoError",
          code: "InvalidState",
          detail: {},
        });
      };
      // Each handler on its own, and a control that refuses one never replaces the run's outcome
      if (control) {
        for (const name of ["drag", "release"] as const) {
          try {
            control[name] = closed;
          } catch {}
        }
      }
      layout.free();
    }
  };
}
