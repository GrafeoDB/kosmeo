// kosmeo on the main thread, for a page without the engine's worker (a CSP that refuses it, or no Worker at all): a
// stand-in that answers as the worker does, stepping kosmeo's Layout in slices of a few ms and yielding between them.
// It loads kosmeo's WASM build (kosmeo/asset, the worker's), or where the page refuses WebAssembly the plain-JS one an
// app opted into (kosmeo-view/js-engine), and only when a run needs it. Any slicing gives the same bytes, so the layout
// is the worker's.
import type { Layout as KosmeoLayout } from "kosmeo/wasm";
import { loadJsBuild, type KosmeoBuild } from "./engine-js.js";
import {
  applyControl,
  doneOf,
  failureOf,
  gpuOf,
  onGpu,
  optionsOf,
  pause,
  relax,
  reopens,
  type EngineControl,
  type EngineFailure,
  type EngineFinishing,
  type EngineReady,
  type EngineRequest,
  type EngineStarted,
  type EngineUpdate,
} from "./engine-run.js";

/** Layout work per slice, in ms: well under a frame, so the page keeps drawing and taking input between slices. */
export const MAIN_SLICE_MS = 6;

/** The most annealing moves an energy run takes per step() call (kosmeo's runner's own bound). */
const ENERGY_MOVES = 16;

const clock = () => performance.timeOrigin + performance.now();

// The smallest module, as kosmeo's own entry probes: only a page that refuses WebAssembly (or has none) fails it.
// Compiled at once, as a CSP refuses that too: 8 bytes are far under the size a browser compiles on this thread
function wasmAllowed(): boolean {
  try {
    new WebAssembly.Module(new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0]));
    return true;
  } catch {
    return false;
  }
}

export class MainThreadEngine {
  onmessage: ((event: { data: EngineUpdate | EngineFailure | EngineReady | EngineStarted | EngineFinishing }) => void) | null = null;
  private ended = false;
  // The layout a drag goes to, as in the worker: the run under way, or the finished one kept for a drag
  private live: KosmeoLayout | null = null;
  private finished = false;
  private relaxing = false;
  // A drag since the last level started, as in the worker
  private dragged = false;

  postMessage(data: EngineRequest | EngineControl): void {
    if ("nodeCount" in data) void this.run(data);
    else void this.control(data);
  }

  /** Stops every run under way and frees the kept layout: nothing more is said. */
  terminate(): void {
    this.ended = true;
    this.free();
  }

  private free(): void {
    try {
      this.live?.free();
    } catch {
      // A build that panicked may refuse even this
    }
    this.live = null;
  }

  private async control(data: EngineControl): Promise<void> {
    const run = this.live;
    this.dragged = true;
    if (!run || !applyControl(run, data) || !this.finished || !reopens(data) || this.relaxing) return;
    this.relaxing = true;
    try {
      await relax(
        run,
        (update) => this.say(update),
        MAIN_SLICE_MS,
        () => this.live === run && !this.ended,
      );
    } catch {
      if (this.live === run) this.free();
    } finally {
      this.relaxing = false;
    }
  }

  // A worker's error event comes from its script failing to load; this one has none
  addEventListener(): void {}
  removeEventListener(): void {}

  private say(data: EngineUpdate | EngineFailure | EngineReady | EngineStarted | EngineFinishing): void {
    if (!this.ended) this.onmessage?.({ data });
  }

  private async run(request: EngineRequest): Promise<void> {
    const received = clock();
    let kosmeo: KosmeoBuild;
    let backend: "wasm" | "js";
    try {
      backend = wasmAllowed() ? "wasm" : "js";
      kosmeo = backend === "wasm" ? await import("kosmeo/asset") : await loadJsBuild();
      await kosmeo.default();
    } catch (error) {
      return this.say(failureOf(error));
    }
    if (this.ended) return;
    // As the worker says it once its build is loaded: the view's guard counts from here
    this.say({ ready: backend, at: clock() });
    const setupAt = performance.now();
    let options: InstanceType<typeof kosmeo.Options> | null = null;
    let run: InstanceType<typeof kosmeo.Layout>;
    try {
      options = optionsOf(kosmeo.Options, request);
      run = new kosmeo.Layout(request.nodeCount, request.edges, options);
    } catch (error) {
      return this.say(failureOf(error));
    } finally {
      options?.free();
    }
    this.free();
    this.live = run;
    this.finished = false;
    let gpu: Awaited<ReturnType<typeof gpuOf>>;
    try {
      gpu = await gpuOf(run, request);
    } catch (error) {
      if (this.live !== run) return;
      this.free();
      return this.say(failureOf(error));
    }
    if (this.live !== run) return;
    this.say({ canDrag: run.canDrag === true });
    // At the time limit kosmeo finishes the run early, as in the worker; none without a limit
    let capped = false;
    const cap = Number.isFinite(request.capMs) ? setTimeout(() => void (capped = true), request.capMs) : undefined;
    const begun = performance.now();
    const setup = begun - setupAt;
    const frameMs = Math.max(request.progressMs, 16);
    let posting = 0;
    // The first frame after the first batch: progress shows as soon as there is any
    let posted = -Infinity;
    let done = false;
    try {
      // As kosmeo's own runner: a force run steps one iteration per call, as many calls as fit the slice, since a
      // multilevel run's coarse steps cost microseconds and its finest level's milliseconds (a batch sized on one level
      // would hold this thread for seconds on the next); an energy run's chunk of annealing moves doubles up to
      // ENERGY_MOVES while a chunk is cheap, and is one move again after a chunk that ran over the slice
      const energy = run.engine === "energy";
      let chunk = 1;
      let level = request.progress ? run.progress().level : 0;
      // A frame per frameMs at most, and one at each level change, as kosmeo's runner frames
      const show = () => {
        if (!request.progress) return;
        const at = run.progress();
        if (at.level === level && performance.now() - posted < frameMs) return;
        const t1 = performance.now();
        posted = t1;
        level = at.level;
        this.say({ positions: run.positions(), done: false, level: at.level, levels: at.levels, sent: clock() });
        posting += performance.now() - t1;
      };
      let slice = performance.now();
      while (!done && !capped && !this.ended) {
        const t0 = performance.now();
        this.dragged = false;
        const there = await gpu.level(() => {
          show();
          return this.dragged || capped ? "hand back" : "go";
        });
        if (this.live !== run) return;
        if (there) {
          show();
          slice = performance.now();
          // The next level may go there too: a step would start it here
          continue;
        }
        done = run.step(chunk);
        if (energy) {
          const took = performance.now() - t0;
          if (took > MAIN_SLICE_MS) chunk = 1;
          else if (took < MAIN_SLICE_MS / 4) chunk = Math.min(chunk * 2, ENERGY_MOVES);
        }
        if (!done) show();
        if (!done && performance.now() - slice >= MAIN_SLICE_MS) {
          await pause(gpu.opening);
          slice = performance.now();
        }
      }
      if (this.ended) return;
      this.say({ finishing: true });
      if (!done) run.finish();
      const stepped = performance.now();
      const result = run.result();
      const timing = {
        backend: `${onGpu(result) ? "gpu" : backend}, main thread`,
        received,
        init: setupAt - (received - performance.timeOrigin),
        setup,
        steps: stepped - begun - posting,
        progress: posting,
        result: performance.now() - stepped,
        sent: clock(),
      };
      const { message } = doneOf(result, request, done, timing);
      result.free();
      this.say(message);
      this.finished = true;
      // A layout that drags stays for a drag after done, until terminate()
      if (!run.canDrag) this.free();
    } catch (error) {
      // terminate() freed it inside a level on the GPU: say() is silent then
      this.say(failureOf(error));
      if (this.live === run) this.free();
    } finally {
      clearTimeout(cap);
      if (this.ended && this.live === run) this.free();
    }
  }
}
