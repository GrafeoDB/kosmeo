// Where a run's levels, or its descent, go: what `device` asks for, the page's GPU opened in the background, and every level handed over
// and taken back. For `runLayout` and for a caller with a step loop of its own (`kosmeo/gpu`). The package's public
// types are in levels.d.ts, which build_js.py writes.
import { perBatch, sharedGpu } from "./driver.js";

/** The part of a Layout a level goes through. */
interface Levels {
  readonly givesLevels: boolean;
  setDeviceReason(reason: string): void;
  takeLevel(atLeast: number): Uint32Array | undefined;
  levelFrame(positions: Int32Array, costs: Uint32Array): void;
  giveLevel(words: Uint32Array): boolean;
}

type Next = () => "go" | "hand back" | "drop";
type Gpu = NonNullable<Awaited<ReturnType<typeof sharedGpu>>>;

// Under `device` "auto", the nodes a graph and a level need for the GPU, and the milliseconds it may take for an
// iteration on 4,096 nodes. An RTX 4090 takes 0.5 (4 after a few idle seconds) and is the faster one from about 3,000
// nodes in Chrome and Firefox; a desktop CPU's integrated GPU takes 1.8 and is faster at no size up to 20,000.
const AUTO_NODES = 3_000, AUTO_PACE = 1;
// Under "auto", the pair steps a descent needs per batch, each a dispatch: the 4090 wins from about 1,200 (1.2 to 2.3
// times as fast at 1,200 to 2,500, 3.5 to 6.6 times from 6,500) and loses below 800, where hubs cut the batches small
const AUTO_STEPS = 2_000;

// The GPU an earlier run opened, until it is lost, and whether it was found too slow for `auto`
let open: Gpu | undefined;
let slow = false;

// Null without WebGPU or without an adapter that gives the CPU's bytes
async function openGpu(): Promise<Gpu | null> {
  const gpu = await sharedGpu();
  if (!gpu) return null;
  if (gpu !== open) slow = false;
  gpu.lost.then(() => (open = undefined));
  return (open = gpu);
}

/** The GPU side of one run of `layout`, made without the `device` "gpu" a Layout refuses. */
export async function gpuLevels(layout: Levels, nodeCount: number, device?: string | null, preset?: string | null) {
  const asked = device === "gpu", atLeast = asked ? 0 : AUTO_NODES;
  // Null: the run stays on the CPU from here on; undefined: not open or not awake yet
  let gpu: Gpu | null | undefined = null;
  // Set when the GPU asked for wasn't there; said at the next level(), when the layout is sure to live
  let missing = false;
  // Under `auto`, while the kernels of a job it had compile
  let compiling = false;
  if (asked) {
    gpu = layout.givesLevels ? (open ?? (await openGpu())) : null;
    if (!gpu) {
      const why = layout.givesLevels ? "no WebGPU adapter here that runs kosmeo" : "this layout doesn't run on the GPU";
      throw Object.assign(new Error(`device "gpu": ${why}`), {
        name: "KosmeoError",
        code: "Unsupported",
        detail: { option: "device", layout: preset ?? "kosmeo" },
      });
    }
    layout.setDeviceReason("asked");
  } else if (device !== "cpu" && layout.givesLevels) {
    layout.setDeviceReason(nodeCount < atLeast ? "size" : "speed");
    if (nodeCount >= atLeast) {
      gpu = undefined;
      // The run starts on the CPU while the GPU opens and wakes: the levels from then on go there
      openGpu().then(async (opened) => {
        const awake = opened && !slow && (await opened.wake(AUTO_PACE));
        // Undefined when it couldn't be measured: the next run tries again
        if (awake === false) slow = true;
        gpu = awake ? opened : null;
        missing = !opened;
      });
    }
  }
  return {
    get opening(): boolean {
      return gpu === undefined;
    },
    async level(next?: Next): Promise<boolean> {
      if (missing) layout.setDeviceReason("unavailable");
      missing = false;
      const job = gpu && !compiling ? layout.takeLevel(atLeast) : undefined;
      if (!gpu || !job) return false;
      if (!asked && perBatch(job) < AUTO_STEPS) {
        gpu = null;
        return false;
      }
      // Under `auto`, a job whose kernels still compile runs here: the layout starts it at its next step
      const ready = asked || gpu.ready(job);
      if (ready !== true) {
        compiling = true;
        ready.then(() => (compiling = false));
        return false;
      }
      // An error in `next` is the caller's, not a failed level
      let dropped = false, thrown: { error: unknown } | undefined;
      const run = await gpu.run(job, {
        onSlice({ positions, costs }) {
          try {
            layout.levelFrame(positions, costs);
            const then = next?.() ?? "go";
            dropped = then === "drop";
            return then;
          } catch (error) {
            thrown = { error };
            return "drop";
          }
        },
      });
      if (thrown) throw thrown.error;
      if (dropped) return false;
      if (run && layout.giveLevel(run)) return true;
      // A level it couldn't run or the layout refused, a lost device: the rest runs on the CPU
      gpu = null;
      layout.setDeviceReason("unavailable");
      return false;
    },
  };
}
