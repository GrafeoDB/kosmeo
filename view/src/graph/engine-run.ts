// kosmeo off the main thread, for engine-wasm.worker.ts and engine-js.worker.ts: each serves one of kosmeo's builds.
// First out: EngineReady, once the build is loaded (or `refused`, where the page refuses WebAssembly). Then, per
// EngineRequest: EngineUpdate messages, the last one done, or one EngineFailure when the engine can't run this layout
// (an option or size it doesn't take yet). Right after a layout starts, EngineStarted says whether it drags, and
// once its steps are over, EngineFinishing comes before the done update (kosmeo's finish and result, unbounded); an
// EngineControl drags a node or releases it, while the run is under way or once it is done (the worker keeps the
// finished layout until the next request, and posts the relax a drag starts as frames, the last one `settled`).
import type { Layout as KosmeoLayout, Options as KosmeoOptions } from "kosmeo/wasm";
import type { LayoutResult as KosmeoResult } from "kosmeo";
import type { LayerData } from "./layers.js";

export interface EngineRequest {
  nodeCount: number;
  /** [source, target] index pairs, flat. */
  edges: Uint32Array;
  preset: string;
  seed: number;
  /** Each node's radius as drawn, in px. */
  size: Float32Array;
  /** Each node's caption box [width, height] in px, flat; null when the view places no captions. */
  captions: Float32Array | null;
  /** The edge length to aim for, in px: the unit of `size` and `captions`. */
  edgeLength: number;
  /** The box the view fits the graph into, [width, height] in px, so kosmeo spaces nodes as drawn; null without one. */
  frame: [number, number] | null;
  /** A warm start: each node's [x, y] (NaN for a new one), its pin (1), and the expanded node; null from scratch. */
  previous: Float32Array | null;
  pinned: Uint8Array | null;
  anchor: number | null;
  /** Whether kosmeo pushes overlapping nodes apart after the run, and how far; undefined leaves kosmeo's own. */
  project?: boolean;
  pushCap?: number;
  /**
   * The 2.5D layers: the type kosmeo hides on a lower layer ("auto" for its choice), with the type names and each
   * node's and edge's type as indices into them. Undefined lays out on one layer.
   */
  hide?: "auto" | { node?: string; edge?: string };
  /** With `previous`: kosmeo's move cap; "hide" for a change of the hidden type. Undefined is kosmeo's ("change"). */
  moveKind?: string;
  /** With `previous`: "new" keeps every node that has a position exactly still and places only the others. */
  place?: "new";
  /** The app's own kosmeo options, set last: its value wins over any above. */
  options?: Record<string, unknown>;
  types?: string[];
  nodeType?: Uint32Array;
  edgeType?: Uint32Array;
  /** The layout time limit: at it, kosmeo finishes the run early (`finish()`). Infinity runs it to its end. */
  capMs: number;
  /** Report the positions on the way (an animated layout); false sends only the final ones. */
  progress: boolean;
  /**
   * At most one report per this many ms (0: one per REPORT_MS, about a frame), and one more at each level change of a
   * force engine: each costs the page a redraw.
   */
  progressMs: number;
}

/** Where a run's time went in the worker, in ms; `received` and `sent` on the shared clock (timeOrigin + now). */
export interface WorkerTiming {
  /** What ran: "gpu" when a level of the layout did there, else the build: "wasm", or "js" where the page refused WebAssembly. */
  backend: string;
  received: number;
  /** Waiting for the WASM module, compiled once when the worker starts. */
  init: number;
  /** Options and the Layout: kosmeo taking the graph in. */
  setup: number;
  steps: number;
  /** Copying and posting the progress positions on the way. */
  progress: number;
  result: number;
  sent: number;
}

/** `converged` and `timing` on the last one: the engine was done before the cap stopped it, and where its time went. */
/**
 * On the last one too: `layers` when the request had `hide`, and the preset that drew the layout when kosmeo routed it
 * to another (an energy preset from 1,000 nodes is drawn as classic), with why.
 */
export type EngineUpdate = {
  positions: Float32Array;
  done: boolean;
  converged?: boolean;
  timing?: WorkerTiming;
  layers?: LayerData;
  drawn?: { as: string; reason: string };
  /** What kosmeo's automatic settings chose (its `chosen`), to show or to pin. */
  chosen?: unknown;
  /** On the last one: the time limit ended the run early, and how far it was (kosmeo's `chosen.stopped`); else null. */
  stopped?: LayoutStopped | null;
  /**
   * On a progress frame: the force engine's level (0 is the coarsest) and how many there are. A frame whose level is
   * not the last frame's holds a whole coarser level's motion.
   */
  level?: number;
  levels?: number;
  /** On a progress frame: when the engine posted it, on the shared clock (timeOrigin + now), for its age on arrival. */
  sent?: number;
  /** On a frame of the relax after a drag on a finished layout: the last one, kosmeo settled. */
  settled?: boolean;
};
/** Right after the layout starts: whether kosmeo drags it live (classic in 2D). */
export type EngineStarted = { canDrag: boolean };
/** The steps are over: kosmeo finishes the run and gives its result, which the time limit does not bound. */
export type EngineFinishing = { finishing: true };
/** A drag to x, y in the coordinates being drawn, or the end of one: `unpin` frees the node, else it stays pinned. */
export type EngineControl = { drag: number; x: number; y: number } | { release: number; unpin: boolean };
/** A run the time limit ended early, as kosmeo reports it: how far it was, from 0 to 1. */
export type LayoutStopped = { early: true; fraction: number };
/** How the kosmeo run that drew a graph went. */
export interface LayoutRan {
  /** The preset that drew it: another than the one asked for where kosmeo routed the graph there. */
  preset: string;
  device: "cpu" | "gpu";
  /** Why there, in kosmeo's words: "asked", "size", "speed", "unavailable" or "unsupported" (kosmeo's API docs say which is which). */
  deviceReason: string;
  /** The time limit, or an energy run's work budget, ended it before its full schedule; the layout is finished and clean. */
  cut: boolean;
  /** From the layout's start to its final positions on screen, in ms. */
  ms: number;
}
/** kosmeo's refusal: its message, and for a KosmeoError its `code` (TooLarge, Unsupported, …) and `detail`. */
export type EngineFailure = { error: string; code?: string; detail?: unknown };
/** The worker's first message: its build is loaded, or the page refused WebAssembly (try the JS build). */
/** `at`: when the build was loaded, on the shared clock (timeOrigin + now), whenever this thread hears of it. */
export type EngineReady = { ready: "wasm" | "js"; at?: number } | { refused: string };

/** How much engine work goes between two progress reports, and the least time between two: about a frame. */
export const REPORT_MS = 16;

// The worker's global scope; the DOM types this package builds with describe a window instead
type WorkerScope = {
  onmessage: ((event: MessageEvent<EngineRequest | EngineControl>) => void) | null;
  postMessage(message: EngineUpdate | EngineFailure | EngineReady | EngineStarted | EngineFinishing, transfer?: Transferable[]): void;
};

const clock = () => performance.timeOrigin + performance.now();

/**
 * Back to the event loop, so a drag lands: scheduler.yield where there is one, else a MessageChannel message (no timer
 * clamp). `opening`: a GPU is opening behind the run, which scheduler.yield, first in line each time, would keep waiting.
 */
export function pause(opening = false): Promise<void> {
  const scheduler = (globalThis as { scheduler?: { yield?: () => Promise<void> } }).scheduler;
  if (!opening && typeof scheduler?.yield === "function") return scheduler.yield();
  return new Promise((resolve) => {
    const { port1, port2 } = new MessageChannel();
    port1.onmessage = () => {
      port1.close();
      resolve();
    };
    port2.postMessage(null);
  });
}

/**
 * The GPU side of a request's run. Rejects as kosmeo refuses `device: "gpu"` where none can run it. Loaded at the first
 * run: a page whose workers start never needs it (each worker has its own copy in its file).
 */
export const gpuOf = async (run: KosmeoLayout, { nodeCount, preset, options }: EngineRequest) =>
  (await import("kosmeo/gpu")).gpuLevels(run, nodeCount, options?.device as string | undefined, (options?.preset as string | undefined) ?? preset);

/** Whether a level of the layout ran on the GPU, as its result says. */
export const onGpu = (result: KosmeoResult): boolean => (result as { chosen?: { device?: string } }).chosen?.device === "gpu";

/** How a run went, from its last message and the preset asked for: all but its time, which the view measures. */
export function ranOf({ chosen, drawn, stopped }: EngineUpdate, asked: string): Omit<LayoutRan, "ms"> {
  const { device, deviceReason, engine, budget } = (chosen ?? {}) as {
    device?: LayoutRan["device"];
    deviceReason?: string;
    engine?: string;
    budget?: { cut: boolean } | null;
  };
  // A force level that uses its whole allowance says `cut` too, at the automatic budget: only an energy run's means less
  return {
    preset: drawn?.as ?? asked,
    device: device ?? "cpu",
    deviceReason: deviceReason ?? "",
    cut: stopped != null || (engine === "energy" && budget?.cut === true),
  };
}

/** A drag or release on the live layout; false where kosmeo refuses it. */
export function applyControl(run: KosmeoLayout, control: EngineControl): boolean {
  try {
    if ("drag" in control) run.drag(control.drag, control.x, control.y);
    else run.release(control.release, control.unpin);
    return true;
  } catch {
    // The view drags only where canDrag said so: a refusal leaves the node moving alone, as before live drag
    return false;
  }
}

/** Whether a control reopens a finished layout: a drag or an unpin does, a release that keeps the pin doesn't. */
export const reopens = (control: EngineControl): boolean => "drag" in control || control.unpin;

/**
 * Steps a finished layout that a drag or unpin reopened until kosmeo has relaxed it (at most 100 iterations per call),
 * a frame per REPORT_MS and the last one `settled`, back to the event loop every `sliceMs` so the next drag lands.
 * Stops when `live()` turns false: a newer request freed the layout.
 */
export async function relax(
  run: KosmeoLayout,
  say: (update: EngineUpdate, moved: Transferable[]) => void,
  sliceMs: number,
  live: () => boolean,
): Promise<void> {
  let posted = performance.now();
  let slice = posted;
  while (live()) {
    const done = run.step(1);
    const now = performance.now();
    if (done || now - posted >= REPORT_MS) {
      posted = now;
      const positions = run.positions();
      say({ positions, done: false, settled: done }, [positions.buffer]);
    }
    if (done) return;
    if (now - slice >= sliceMs) {
      await pause();
      slice = performance.now();
    }
  }
}

/**
 * Sets an option only this kosmeo build has: one it lacks throws, so the view falls back visibly rather than running
 * with kosmeo's default under the name of the setting asked for.
 */
function setNew(options: KosmeoOptions, name: string, value: unknown): void {
  if (!(name in Object.getPrototypeOf(options))) throw new Error(`this kosmeo build has no ${name} option`);
  (options as unknown as Record<string, unknown>)[name] = value;
}

/**
 * Serves layouts with one of kosmeo's builds: its module loads as the worker starts, before any request, so a worker
 * started ahead of the layout has it ready.
 */
export function serve(init: () => Promise<unknown>, Layout: typeof KosmeoLayout, Options: typeof KosmeoOptions, backend: "wasm" | "js"): void {
  // Read here, not at the module's top: the main thread imports this module too, also where there is no `self` (SSR)
  const scope = self as unknown as WorkerScope;
  const ready = init();
  ready.then(
    () => scope.postMessage({ ready: backend, at: clock() }),
    (error: unknown) => scope.postMessage({ refused: error instanceof Error ? error.message : String(error) }),
  );

  // The layout a drag goes to: the run under way, or the last one finished, kept for a drag until the next request
  let live: KosmeoLayout | null = null;
  let finished = false;
  let relaxing: KosmeoLayout | null = null;
  // A drag since the last level started: one on the GPU comes back, as nodes are held here
  let dragged = false;
  const free = () => {
    try {
      live?.free();
    } catch {
      // A build that panicked may refuse even this; the next request builds a new layout
    }
    live = null;
  };
  const say = (update: EngineUpdate, moved: Transferable[]) => scope.postMessage(update, moved);

  scope.onmessage = async ({ data }) => {
    if (!("nodeCount" in data)) {
      const run = live;
      dragged = true;
      // A drag or an unpin reopens a finished layout; a release that keeps the pin moves nothing
      if (!run || !applyControl(run, data) || !finished || !reopens(data) || relaxing === run) return;
      relaxing = run;
      try {
        await relax(run, say, REPORT_MS, () => live === run);
      } catch {
        // A panic in the relax: the layout is gone, later drags move the node alone
        if (live === run) free();
      } finally {
        if (relaxing === run) relaxing = null;
      }
      return;
    }
    const request = data;
    free();
    const received = clock();
    const { nodeCount, edges, capMs, progress, progressMs } = request;
    let run: KosmeoLayout;
    let setupAt: number;
    let options: KosmeoOptions | null = null;
    try {
      await ready;
      setupAt = performance.now();
      options = optionsOf(Options, request);
      run = new Layout(nodeCount, edges, options);
    } catch (error) {
      scope.postMessage(failureOf(error));
      return;
    } finally {
      options?.free();
    }
    live = run;
    finished = false;
    // kosmeo says nothing throws once a layout starts, but for a GPU asked for and not there; a panic in its build still
    // can, and is said as a failure, so the view falls back instead of waiting for its guard with the graph on its seed
    // positions
    try {
      const gpu = await gpuOf(run, request);
      if (live !== run) return;
      scope.postMessage({ canDrag: run.canDrag === true });
      const begun = performance.now();
      const waited = setupAt - (received - performance.timeOrigin);
      const setup = begun - setupAt;
      let posting = 0;
      let posted = begun;
      let done = false;
      let slice = begun;
      // A force engine steps one iteration per call, as kosmeo's runner does, so no call crosses a level (its coarse
      // levels cost microseconds a step, its finest milliseconds). An energy run batches: a few steps first, to learn
      // what one costs on this graph, then about REPORT_MS of them
      const energy = run.engine === "energy";
      let batch = energy ? 10 : 1;
      let level = progress ? run.progress().level : 0;
      const everyMs = Math.max(progressMs, REPORT_MS);
      // A frame per everyMs at most, and one at each level change, as kosmeo's runner frames
      const show = (t0: number) => {
        if (!progress) return;
        const at = run.progress();
        if (at.level === level && t0 - posted < everyMs) return;
        const t1 = performance.now();
        posted = t1;
        level = at.level;
        const positions = run.positions();
        scope.postMessage({ positions, done: false, level: at.level, levels: at.levels, sent: clock() }, [positions.buffer]);
        posting += performance.now() - t1;
      };
      while (!done && performance.now() - begun < capMs) {
        const t0 = performance.now();
        dragged = false;
        const there = await gpu.level(() => {
          show(performance.now());
          return dragged || performance.now() - begun >= capMs ? "hand back" : "go";
        });
        if (live !== run) return;
        if (there) {
          show(performance.now());
          slice = performance.now();
          // The next level may go there too: a step would start it here
          continue;
        }
        done = run.step(batch);
        if (energy) {
          const each = (performance.now() - t0) / batch;
          batch = Math.max(1, Math.floor(REPORT_MS / Math.max(each, 0.001)));
        }
        if (done) continue;
        show(t0);
        // A drag sent while the layout runs lands between two batches, and a GPU still opening gets its turn
        if ((progress || gpu.opening) && performance.now() - slice >= REPORT_MS) {
          await pause(gpu.opening);
          slice = performance.now();
          // A newer request took the worker and freed this layout
          if (live !== run) return;
        }
      }
      scope.postMessage({ finishing: true } satisfies EngineFinishing);
      // The time limit: kosmeo takes its last scale step, so result() is a clean, finished layout
      if (!done) run.finish();
      const stepped = performance.now();
      const result = run.result();
      const timing = {
        backend: onGpu(result) ? "gpu" : backend,
        received,
        init: waited,
        setup,
        steps: stepped - begun - posting,
        progress: posting,
        result: performance.now() - stepped,
        sent: clock(),
      };
      const { message, moved } = doneOf(result, request, done, timing);
      scope.postMessage(message, moved);
      result.free();
      finished = true;
      // A layout that drags stays for a drag after done; the next request frees it
      if (!run.canDrag) free();
    } catch (error) {
      // A newer request freed this layout inside a level on the GPU: nobody waits for it
      if (live !== run) return;
      scope.postMessage(failureOf(error));
      free();
    }
  };
}

/** kosmeo's Options for a request: the view's settings, then the app's own, set last. Throws as kosmeo refuses them. */
export function optionsOf(
  Options: typeof KosmeoOptions,
  {
    preset,
    previous,
    pinned,
    anchor,
    seed,
    size,
    captions,
    edgeLength,
    frame,
    project,
    pushCap,
    hide,
    moveKind,
    place,
    options: app,
    types,
    nodeType,
    edgeType,
  }: EngineRequest,
): KosmeoOptions {
  const options = new Options();
  try {
    options.preset = preset;
    options.seed = seed;
    options.size = size;
    options.captions = captions;
    options.edgeLength = edgeLength;
    // Both or neither: result() then fits the layout to the frame and separates the nodes as drawn
    if (frame) [options.frameWidth, options.frameHeight] = frame;
    // grafeo-ui reads no measures from result(): without a frame they would cost it hundreds of ms at 9,001 nodes
    setNew(options, "measures", false);
    // The warm start; kosmeo's default move cap ("change", half an edge on average) is the one for every path here
    if (previous) setNew(options, "previous", previous);
    if (pinned) setNew(options, "pinned", pinned);
    if (anchor !== null) setNew(options, "anchor", anchor);
    if (project !== undefined) setNew(options, "project", project);
    if (pushCap !== undefined) setNew(options, "pushCap", pushCap);
    if (moveKind !== undefined) setNew(options, "moveKind", moveKind);
    if (place !== undefined) setNew(options, "place", place);
    if (hide !== undefined) {
      setNew(options, "types", types);
      setNew(options, "nodeType", nodeType);
      setNew(options, "edgeType", edgeType);
      setNew(options, "hide", hide);
    }
    // A Layout refuses `device: "gpu"`, which is gpuOf's to take
    for (const [name, value] of Object.entries(app ?? {})) setNew(options, name, name === "device" && value === "gpu" ? "auto" : value);
    return options;
  } catch (error) {
    options.free();
    throw error;
  }
}

/** kosmeo's refusal as a message: for a KosmeoError (as its isKosmeoError checks: the name and a code), its code and detail. */
export function failureOf(error: unknown): EngineFailure {
  const typed = error instanceof Error && error.name === "KosmeoError" && typeof (error as { code?: unknown }).code === "string";
  const { code, detail } = typed ? (error as unknown as { code: string; detail: unknown }) : { code: undefined, detail: undefined };
  return { error: error instanceof Error ? error.message : String(error), ...(typed ? { code, detail } : {}) };
}

/** A run's last message, from its result (which the caller frees after), and the buffers it hands over. */
export function doneOf(
  result: KosmeoResult,
  { preset, hide, types, edgeType }: EngineRequest,
  converged: boolean,
  timing: WorkerTiming,
): { message: EngineUpdate; moved: ArrayBuffer[] } {
  // Stopped by the cap or done: result()'s positions are the ones to keep (fitted to the frame, pushed apart if asked)
  const positions = result.positions;
  const hidden = hide === undefined ? null : (result.hidden as LayerData["hidden"]);
  // A build before hiddenTypes has the one hidden type only
  const hiddenTypes: LayerData["hiddenTypes"] =
    hide === undefined ? [] : ((result.hiddenTypes as LayerData["hiddenTypes"]) ?? (hidden ? [{ ...hidden, hiddenNodes: 0 }] : []));
  // kosmeo's layers are per node: a hidden relationship type puts its edges on the lower layer here
  const lowTypes = new Set(hiddenTypes!.filter((h) => h.kind === "edge").map((h) => types?.indexOf(h.type) ?? -1));
  const edgeLayer = lowTypes.size > 0 && edgeType ? Int8Array.from(edgeType, (t) => (lowTypes.has(t) ? -1 : 0)) : undefined;
  const hideCandidates = result.hideCandidates as LayerData["hideCandidates"];
  const layers: LayerData | undefined =
    hide === undefined
      ? undefined
      : {
          layer: result.layer,
          opacity: result.opacity,
          derived: result.derived,
          hidden,
          hiddenTypes,
          ...(hideCandidates ? { hideCandidates } : {}),
          ...(edgeLayer ? { edgeLayer } : {}),
        };
  const moved = [
    positions.buffer,
    ...(layers ? [layers.layer.buffer, layers.opacity.buffer, layers.derived.buffer] : []),
    ...(edgeLayer ? [edgeLayer.buffer] : []),
  ];
  // A build before drawnAs leaves it undefined
  const drawnAs = (result as { drawnAs?: string }).drawnAs;
  const reason = (result as { drawnReason?: string }).drawnReason ?? "";
  const drawn = (drawnAs && drawnAs !== preset) || reason ? { as: drawnAs ?? preset, reason } : undefined;
  const chosen = (result as { chosen?: { stopped?: LayoutStopped | null } }).chosen;
  return { message: { positions, done: true, converged, timing, layers, drawn, chosen, stopped: chosen?.stopped ?? null }, moved: moved as ArrayBuffer[] };
}
