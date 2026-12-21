import type { PresetName } from "../graph3d/names.js";
import type { MultiDirectedGraph } from "graphology";
import EngineJs from "./engine-js.js";
import EngineWasm from "./engine-wasm.js";
import { MainThreadEngine } from "./engine-main.js";
import { circularLayout } from "./layouts.js";
import {
  ranOf,
  type EngineControl,
  type EngineFailure,
  type EngineFinishing,
  type EngineReady,
  type EngineRequest,
  type EngineStarted,
  type EngineUpdate,
  type LayoutRan,
  type LayoutStopped,
} from "./engine-run.js";
import type { LayoutEngineOptions } from "./GraphView.js";
import type { HideChoice, LayerData } from "./layers.js";
import { LABEL_BOX, PLACED_LABELS_MAX } from "./labels.js";
import { buildGraph } from "./model.js";
import { prefersReducedMotion } from "./motion.js";
import { graphData, type GraphInput } from "./data.js";

/** The layout time limit: at it, kosmeo finishes the run early, clean (GraphView's `layoutCapMs` default). */
export const LAYOUT_CAP_MS = 30_000;

export interface LayoutRun {
  isRunning(): boolean;
  /** Stops the layout where it is and frees the worker. Safe to call more than once. */
  stop(): void;
  /** A run started `quiet`: from now on it writes its progress, as the renderer draws the graph. */
  reveal?(): void;
  /** Where this run's time went, once done; null before, and for a run that fell back. */
  timing?(): EngineTiming | null;
  /** The time limit ended this run early, and how far it was; null before it is done, and for a run that ran to its end. */
  stopped?(): LayoutStopped | null;
  /** How this run went, drawn at `at` (performance.now); null before it is done, and where kosmeo drew nothing. */
  ran?(at: number): LayoutRan | null;
  /** kosmeo drags this layout live (classic in 2D): known once it starts, false before. */
  canDrag?(): boolean;
  /**
   * Holds a node at x, y (graph units) and lets the graph follow, while the layout runs or, for a `live` run, once it
   * is done. Nothing where kosmeo doesn't drag the layout.
   */
  drag?(id: string, x: number, y: number): void;
  /** Ends a node's drag: it stays pinned where it is, or with `unpin` kosmeo frees it (a pin from before too). */
  release?(id: string, unpin?: boolean): void;
}

export interface LayoutOptions {
  /**
   * The layout runs on a copy, and the graph gets the final positions in one update when it stops: for a layout
   * nobody watches (held behind the layout note), so the renderer does not draw every step of it. Meanwhile, `x` and
   * `y` set on the graph are overwritten at the stop, and nodes or edges added to it are not laid out.
   */
  detached?: boolean;
  /**
   * The run keeps its progress to itself until `reveal()`, for a run started before the renderer has the
   * graph: nobody draws the steps yet, and writing them would only cost the page time.
   */
  quiet?: boolean;
  /** Called when kosmeo refused the layout, with what laid the graph out instead. */
  onFallback?(fallback: LayoutFallback): void;
  /**
   * A layout kosmeo drags keeps its engine once done, so `drag` and `release` still move the graph, until `stop()`:
   * a view that shows the graph. Without it, the engine is handed back at done.
   */
  live?: boolean;
}

/**
 * A layout kosmeo refused, and what laid the graph out instead: first "classic" with the view's own settings (the app's
 * `layoutOptions` left out), and "circular" when kosmeo refused that too.
 */
export interface LayoutFallback {
  /** The preset kosmeo refused. */
  preset: string;
  ran: "classic" | "circular";
  /** kosmeo's message, and for a KosmeoError its code (TooLarge, InvalidOption, …) and detail. */
  error: string;
  code?: string;
  detail?: unknown;
}

/**
 * The kosmeo presets the view runs: all twelve of its standard layouts, as src/graph3d/names.ts copies them from
 * kosmeo's presetNames(). "kosmeo" is kosmeo's own default (the tightest of its force presets, formerly "tight").
 */
export type EnginePreset = PresetName;

/** Room after the cap for the worker's last message (the projected positions) before the run stops without it. */
const ENGINE_GRACE_MS = 1000;
// Before the layout starts, the guard also waits this long for kosmeo to build it (seconds on a large graph), and
// stops an engine that never starts one
const ENGINE_BUILD_MS = 30_000;

/**
 * The edge length kosmeo aims for, in px: the earlier engine's median edge, as drawn after the fit on a 460 by 420
 * stage, was 32 to 82 px on the lab graphs (37 on the home sample, 52 to 54 on sparse and Karate).
 */
export const ENGINE_EDGE_LENGTH = 55;

/** Where the last kosmeo run's time went, in ms, from the view's call to positions applied: for the ladder report. */
export interface EngineTiming {
  /** kosmeo's build that ran: "wasm", or "js" where the page refused WebAssembly. */
  backend: string;
  /** Building the typed arrays from the graph. */
  prepare: number;
  /** From posting the request to the worker taking it: starting the worker and loading its module, if not ready. */
  start: number;
  /** In the worker: waiting for the WASM module, taking the graph in, stepping, posting progress, result(). */
  init: number;
  setup: number;
  steps: number;
  progress: number;
  result: number;
  /** From the worker posting the positions to this thread receiving them. */
  output: number;
  /** Writing the final positions to the graph, and the progress positions on the way (all of them, summed). */
  apply: number;
  applyProgress: number;
  /** The progress drawn: `frames` written, and the last one's cost on this thread in ms (0 when none was drawn). */
  smoothing: { frames: number; writeMs: number };
  /** The final tween from the last drawn frame to the final positions: how long it took, and its frames (0 when none). */
  tween: { ms: number; frames: number };
  /** From the call to the final positions applied (the tween's end); the tween's start is `total - tween.ms`. */
  total: number;
  /**
   * The worker's start, as far as it fell after the call: `lead` how long before the call it was started (0 when the
   * run started it), `chunk` loading its code, `boot` its build loading in the worker (WASM compiled).
   */
  lead: number;
  chunk: number;
  boot: number;
  /** When the worker had its build loaded, by its own clock, from the call: negative when it was ready before. */
  loaded: number;
  /** Of `start`: the request's trip, from this thread posting it to the worker taking it up. */
  trip: number;
  /** The call and the final positions applied, on this page's clock (performance.now). */
  calledAt: number;
  appliedAt: number;
}

/** The last kosmeo run's timing on the page, any view's: for the demo and the ladder report. A view reads its run's own. */
export let lastEngineTiming: EngineTiming | null = null;

const clock = () => performance.timeOrigin + performance.now();

/** How long the page's engine worker stays after the last view lets go of it, so a remount finds it warm. */
export const ENGINE_IDLE_MS = 10_000;

// kosmeo's code is in the workers' own files, fetched by the worker when it starts: a page that never lays out with it
// loads none of it, and the plain-JS build only where the page refuses WebAssembly and the app imported
// kosmeo-view/js-engine (without it, EngineJs throws and the run goes to this thread, which says why it can't lay out)
const workerOf = (build: "wasm" | "js") => (build === "wasm" ? EngineWasm : EngineJs);
// Set once a worker reports the page refused WebAssembly: later workers start on the JS build at once
let wasmRefused = false;
// Set once a worker could not start (a CSP that refuses workers, or its code did not load): later runs go to the main
// thread at once, without another refused worker and its console error
let workersRefused = false;

/** When a slot's worker was started, its code chunk in, and its build loaded (performance.now). */
/** `live`: the worker once constructed, its build loading or loaded (a request posted to it waits for the build). */
type Boot = { spawned: number; chunk?: number; ready?: number; loaded?: number; live?: Worker | null };

/** Starts a worker on kosmeo's build and resolves once the build is loaded: the JS one where WebAssembly is refused. */
async function readyWorker(boot: Boot): Promise<Worker> {
  const js = wasmRefused;
  const Engine = workerOf(js ? "js" : "wasm");
  boot.chunk = performance.now();
  const worker = new Engine();
  boot.live = worker;
  const answer = await new Promise<EngineReady>((resolve, reject) => {
    const heard = ({ data }: MessageEvent) => {
      if (!data || typeof data !== "object" || !("ready" in data || "refused" in data)) return;
      worker.removeEventListener("message", heard);
      resolve(data as EngineReady);
    };
    worker.addEventListener("message", heard);
    worker.addEventListener("error", () => reject(new Error("the page refused the engine worker")), { once: true });
  });
  if ("ready" in answer) {
    boot.ready = performance.now();
    // The worker's own time for it: this thread may hear of it later, busy with the view
    if (answer.at !== undefined) boot.loaded = answer.at - performance.timeOrigin;
    return worker;
  }
  boot.live = null;
  worker.terminate();
  if (js) throw new Error(answer.refused);
  wasmRefused = true;
  return readyWorker(boot);
}

type EngineSlot = { worker: Promise<Worker>; failed: boolean; busy: boolean; ended: boolean; boot: Boot };
// The page's one engine worker, its build loaded when it started; the views that use kosmeo hold it (`users`), and
// it ends ENGINE_IDLE_MS after the last one lets go. `failed`: the page refused it, or its code did not load
let shared: EngineSlot | null = null;
let users = 0;
let idle: ReturnType<typeof setTimeout> | undefined;

function spawnEngine(): EngineSlot {
  const boot: Boot = { spawned: performance.now() };
  const own: EngineSlot = { worker: readyWorker(boot), failed: false, busy: false, ended: false, boot };
  own.worker.then(
    (worker) => (own.ended ? worker.terminate() : worker.addEventListener("error", () => void (own.failed = true), { once: true })),
    () => {
      own.failed = true;
      workersRefused = true;
    },
  );
  return own;
}

/** Ends a slot's worker, now or once it has started. */
function endSlot(slot: EngineSlot): void {
  slot.ended = true;
  slot.worker.then(
    (worker) => worker.terminate(),
    () => {},
  );
}

/** Starts the page's engine worker if it has none. */
function startEngine(): void {
  if (shared || typeof Worker !== "function" || workersRefused) return;
  shared = spawnEngine();
}

/** Ends the page's engine worker once nobody holds it and it runs nothing, after the idle grace. */
function idleEngine(): void {
  clearTimeout(idle);
  if (users > 0) return;
  idle = setTimeout(() => {
    if (users > 0 || !shared || shared.busy) return;
    endSlot(shared);
    shared = null;
  }, ENGINE_IDLE_MS);
}

/**
 * Holds the page's engine worker for a view that lays graphs out with kosmeo, starting it (and its WASM) ahead of the
 * first layout. Returns the release; the worker ends ENGINE_IDLE_MS after the last view releases it.
 */
export function holdEngine(): () => void {
  users++;
  clearTimeout(idle);
  startEngine();
  let held = true;
  return () => {
    if (!held) return;
    held = false;
    users--;
    idleEngine();
  };
}

/**
 * A layout that starts from where the nodes are (kosmeo's warm start): an expansion, an edit, or pins. kosmeo keeps
 * the positions it is given in their coordinates, and the nodes not pinned move little.
 */
export interface EngineWarm {
  /** Where nodes are now; a node not in here is new, and kosmeo places it (around `anchor`, or by its neighbours). */
  previous: Map<string, { x: number; y: number }>;
  /**
   * The hidden type changed: the view's own preset (not ENGINE_WARM_PRESET), with kosmeo's "hide" move cap, which holds
   * the visible nodes where they are (exactly, on the presets that take no previous positions) and places the hidden.
   */
  hideMove?: boolean;
  /** Nodes kept exactly where `previous` has them. */
  pinned: Set<string>;
  /** The expanded node: kosmeo seeds the new nodes in rings around it. */
  anchor: string | null;
  /** An expansion: every node in `previous` stays exactly where it is, and kosmeo places only the new ones. */
  placeNew?: boolean;
  /** Located nodes, pinned, under the view's own preset, which holds them (`LOCATED_LAYOUTS`): it runs, not ENGINE_WARM_PRESET. */
  holds?: boolean;
}

/**
 * Lays a result's nodes out with a kosmeo preset, as GraphView does (its worker, or this thread where the page refuses
 * workers; a refused preset falls back to classic, then a circle) and resolves to each node's position by id, in the
 * view's graph units (an edge about 55 long). For an app that places a graph once, such as a sample it then shows with
 * `layout="given"`, without importing kosmeo itself. A result under 2 nodes resolves at once, its node at (0, 0).
 */
export function layoutPositions<T extends GraphInput>(
  result: T,
  preset: EnginePreset = "classic",
  options?: LayoutEngineOptions,
): Promise<Map<string, { x: number; y: number }>> {
  const graph = buildGraph(graphData(result.nodes, result.edges));
  return new Promise((resolve) => {
    const done = () => resolve(new Map(graph.mapNodes((id, { x, y }) => [id, { x, y }])));
    startEngineLayout(graph, preset, done, LAYOUT_CAP_MS, { detached: true }, undefined, null, null, null, options ?? null);
  });
}

/**
 * The preset for a warm start (an expansion, an edit, drag pins): it takes previous positions, pins, an anchor and place
 * "new". Located nodes are held by the view's own preset where it takes pins (`EngineWarm.holds`).
 */
export const ENGINE_WARM_PRESET: EnginePreset = "classic";

/**
 * Starts a kosmeo preset in a web worker, from the graph's current positions: it writes `x` and `y` (never of a
 * `fixed` node), finishes early at `capMs` (0 or null: no limit) or stops on `stop()`, then calls `onStop` once. Colour and label changes to the graph
 * do not restart it. Where the worker can't run (no workers,
 * a CSP that refuses it), kosmeo runs on this thread in slices instead. A layout kosmeo refuses (a graph or option the
 * preset doesn't take) runs again as classic with the view's own settings, then as a circle, each said to `onFallback`.
 */
export function startEngineLayout(
  graph: MultiDirectedGraph,
  preset: EnginePreset,
  onStop: () => void,
  capMs: number | null = LAYOUT_CAP_MS,
  { detached = false, quiet: startQuiet = false, onFallback, live: keepLive = false }: LayoutOptions = {},
  /** The caption's width in px for a label, as the renderer draws it; without it, no caption boxes are passed. */
  captionWidth?: (label: string) => number,
  /** The box the view fits the graph into, [width, height] in px; null when the stage has no size. */
  frame: [number, number] | null = null,
  /** Start from where the nodes are, with ENGINE_WARM_PRESET unless `holds` (or `hideMove`) keeps `preset`; null lays out from scratch. */
  warm: EngineWarm | null = null,
  /** The 2.5D layers: the types to hide (by node label or relationship type), and where kosmeo's layers go once done. */
  layers: { hide: HideChoice; onLayers(data: LayerData): void } | null = null,
  /** The app's kosmeo options (GraphView's `layoutOptions`), applied over everything above. */
  options: LayoutEngineOptions | null = null,
): LayoutRun {
  if (graph.order < 2) {
    // Nothing to lay out: report the stop after the caller has the handle
    queueMicrotask(onStop);
    return { isRunning: () => false, stop: () => {} };
  }
  let quiet = startQuiet;
  const limit = capMs || Infinity;
  // After a refusal: classic, without the app's options
  let plain = false;
  // After a refusal of the GPU the app asked for: its other options, wherever it can run
  let anyDevice = false;
  const called = performance.now();
  let index = new Map<string, number>();
  // The request from the graph and the buffers it hands over; built again for the JS build's worker when the page
  // refuses WebAssembly after the request went to the WASM one, which took the buffers
  // The frame kosmeo fits the result to, until it refuses one for this preset and size
  let framed = frame;
  const build = (): { request: EngineRequest; moved: ArrayBuffer[] } => {
    index = new Map();
    // Each node's drawn radius, and its caption's box where the view places captions (up to PLACED_LABELS_MAX nodes)
    const size = new Float32Array(graph.order);
    const captioned = captionWidth && graph.order <= PLACED_LABELS_MAX;
    const captions = captioned ? new Float32Array(graph.order * 2) : null;
    // A warm start: each node's position (NaN for a new one), its pin, and the expanded node's index
    const previous = warm ? new Float32Array(graph.order * 2).fill(NaN) : null;
    const pinned = warm ? new Uint8Array(graph.order) : null;
    let anchor: number | null = null;
    // With layers: each node's label and each edge's type as an index into `types` ("" for a node without a label)
    const types = new Map<string, number>();
    const typeOf = (name: unknown) => {
      const key = typeof name === "string" ? name : "";
      if (!types.has(key)) types.set(key, types.size);
      return types.get(key)!;
    };
    const nodeType = layers ? new Uint32Array(graph.order) : null;
    // The graph's own edges: the derived ones of a lower layer are drawn only, never laid out
    const own = graph.filterEdges((_edge, attrs) => attrs.derived !== true);
    const edgeType = layers ? new Uint32Array(own.length) : null;
    graph.forEachNode((id, attrs) => {
      const i = index.size;
      index.set(id, i);
      size[i] = attrs.size as number;
      if (nodeType) nodeType[i] = typeOf(attrs.category);
      if (warm) {
        const at = warm.previous.get(id);
        if (at) [previous![i * 2], previous![i * 2 + 1]] = [at.x, at.y];
        if (at && warm.pinned.has(id)) pinned![i] = 1;
        if (id === warm.anchor) anchor = i;
      }
      if (captions && typeof attrs.label === "string") {
        captions[i * 2] = captionWidth!(attrs.label);
        captions[i * 2 + 1] = LABEL_BOX;
      }
    });
    const edges = new Uint32Array(own.length * 2);
    let at = 0;
    for (const edge of own) {
      if (edgeType) edgeType[at / 2] = typeOf(graph.getEdgeAttribute(edge, "relType"));
      edges[at++] = index.get(graph.source(edge))!;
      edges[at++] = index.get(graph.target(edge))!;
    }

    // The app gives a length per edge of its own list: those of the edges the view left out go. Any other count stays as
    // it is, for kosmeo to refuse. A warm start the view itself runs as classic, which takes none, goes without
    const runs = plain || (warm && !warm.hideMove && !warm.holds) ? ENGINE_WARM_PRESET : preset;
    const left = graph.getAttribute("left") as Set<number> | undefined;
    const { edgeLengths: lengths, ...app } = options ?? {};
    const edgeLengths = runs !== preset ? null : left?.size && lengths?.length === own.length + left.size ? lengths.filter((_, i) => !left.has(i)) : lengths;

    const request: EngineRequest = {
      nodeCount: graph.order,
      edges,
      preset: runs,
      ...(warm?.hideMove ? { moveKind: "hide" } : {}),
      ...(warm?.placeNew ? { place: "new" as const } : {}),
      previous,
      pinned,
      anchor,
      seed: ENGINE_SEED,
      size,
      captions,
      edgeLength: ENGINE_EDGE_LENGTH,
      frame: framed,
      ...enginePush,
      ...(layers ? { hide: layers.hide, types: [...types.keys()], nodeType: nodeType!, edgeType: edgeType! } : {}),
      ...(options && !plain
        ? { options: { ...app, ...(edgeLengths ? { edgeLengths } : {}), ...(anyDevice ? { device: "auto" } : {}) } as Record<string, unknown> }
        : {}),
      capMs: limit,
      progress: !detached && graph.order <= engineProgress.maxNodes,
      progressMs: graph.order > engineProgress.fewAbove ? engineProgress.fewMs : graph.order > engineProgress.everyAbove ? engineProgress.everyMs : 0,
    };
    const moved = [edges.buffer, size.buffer, captions?.buffer, previous?.buffer, pinned?.buffer, nodeType?.buffer, edgeType?.buffer];
    return { request, moved: moved.filter((b) => b !== undefined) };
  };
  let built: ReturnType<typeof build> | null = build();

  const prepare = performance.now() - called;
  let applyProgress = 0;
  let running = true;
  let slot: EngineSlot | null = null;
  // The slot's worker once it is ready and this run is on it
  let worker: Worker | null = null;
  let ready = 0;
  // kosmeo on this thread, once the worker could not run
  let here: MainThreadEngine | null = null;
  // A detached run keeps the latest positions here and writes them once, at the stop
  let latest: Float32Array | null = null;
  // Progress is drawn at most once a frame, the newest positions only: writing every message as it came queued the
  // final positions behind stale ones (at 9,001 nodes, 400 ms)
  let shown: Float32Array | null = null;
  let paint = 0;
  const smoothing = { frames: 0, writeMs: 0 };
  // The last progress frame drawn, where the final tween starts from
  let drawn: Float32Array | null = null;
  // Whether kosmeo drags this layout; `live`: done, its engine kept for a drag; the nodes the pointer placed, held or
  // dropped and pinned, which frames don't write: a frame is a trip behind the pointer, and kosmeo's 32-bit floats
  // would move a pin off the exact place it was dropped
  let canDrag = false;
  let live = false;
  const holding = new Set<number>();

  // In place, then the one event updateEachNodeAttributes sends: a new attribute object per node cost most of a progress
  // frame (at 9,001 nodes 44 of 73 ms, against under 1 ms in place), and every reader reads x and y at the time
  const write = (positions: Float32Array) => {
    graph.forEachNode((node, attr) => {
      const i = index.get(node);
      if (i === undefined || attr.fixed || holding.has(i)) return;
      attr.x = positions[i * 2];
      attr.y = positions[i * 2 + 1];
    });
    graph.emit("eachNodeAttributesUpdated", { hints: { attributes: ["x", "y"] } });
  };
  // One frame of progress: the newest positions
  const paintProgress = () => {
    paint = 0;
    if (!shown || (!running && !live)) return;
    const t1 = performance.now();
    write(shown);
    drawn = shown;
    shown = null;
    smoothing.writeMs = performance.now() - t1;
    smoothing.frames++;
    applyProgress += smoothing.writeMs;
  };
  // A finished run hands its worker back as the page's (or ends it, when the page has another); a stopped or failed
  // run ends its worker, as the only way to stop the engine mid-run, and the page's is started again for the next
  const end = (keep = false) => {
    cancelAnimationFrame(paint);
    shown = null;
    if (worker) {
      worker.onmessage = null;
      worker.removeEventListener("error", fallBack);
    }
    worker = null;
    here?.terminate();
    if (slot) {
      if (keep && (!shared || shared === slot)) {
        slot.busy = false;
        shared = slot;
      } else {
        endSlot(slot);
        if (shared === slot) {
          shared = null;
          if (users > 0) startEngine();
        }
      }
      idleEngine();
    }
    slot = null;
  };
  const stop = (finished = false) => {
    // Positions not written yet (a detached run's, or a progress frame still to come) are the newest there are
    const last = latest ?? shown;
    clearTimeout(guard);
    // A finished layout that drags keeps its engine for a drag after done, until stop() again
    live = finished && keepLive && canDrag && worker !== null;
    if (!live) end(finished);
    if (last) write(last);
    latest = null;
    if (running) {
      running = false;
      onStop();
    }
  };
  // The worker can't run (the page refused it, or its code did not load): the same request on this thread
  const fallBack = () => {
    if (!running || here) return;
    end();
    latest = null;
    here = new MainThreadEngine();
    send(here as unknown as Worker, false);
  };
  // The request again, as it now builds, to the same engine
  const resend = () => {
    const { request, moved } = build();
    sentPreset = request.preset;
    posted = clock();
    arm(ENGINE_BUILD_MS);
    worker!.postMessage(request, moved);
  };
  // kosmeo refused the layout: classic with the view's own settings (unless that was the request), then a circle
  const refused = ({ error, code, detail }: EngineFailure) => {
    const asked = sentPreset;
    const option = code === "Unsupported" ? (detail as { option?: string } | undefined)?.option : undefined;
    // No GPU here, or none for this preset: the same layout on the CPU, so nothing fell back
    if (option === "device" && !anyDevice && !plain) {
      anyDevice = true;
      return resend();
    }
    // A preset that takes no frame at this size (focus and grouped from 1,000 nodes) runs again without one: the
    // camera's fit frames it instead, and nothing fell back
    if (option === "frame" && framed !== null) {
      framed = null;
      return resend();
    }
    const said = { preset: asked, error, ...(code === undefined ? {} : { code, detail }) };
    if (!plain && !(asked === ENGINE_WARM_PRESET && !options)) {
      plain = true;
      framed = frame;
      onFallback?.({ ...said, ran: "classic" });
      return resend();
    }
    onFallback?.({ ...said, ran: "circular" });
    latest = null;
    shown = null;
    circularLayout(graph);
    stop(true);
  };
  // Stops a run whose engine never answers. It counts from when the engine can start, not from the call: a worker whose
  // build is still loading (or kosmeo loading on this thread) has not begun its own cap, so the guard starts when the
  // engine says it is ready, or as a request goes to one that already is (classic again after a refusal included)
  let guard: ReturnType<typeof setTimeout> | undefined;
  const arm = (build = 0) => {
    clearTimeout(guard);
    if (Number.isFinite(limit)) guard = setTimeout(stop, limit + ENGINE_GRACE_MS + build);
  };
  let timing: EngineTiming | null = null;
  let stoppedEarly: LayoutStopped | null = null;
  let went: ReturnType<typeof ranOf> | null = null;

  // The page's worker when it is free, else one of this run's own (two views laying out at once); none without workers
  const mine = typeof Worker !== "function" || workersRefused ? null : (slot = shared && !shared.busy && !shared.failed ? shared : spawnEngine());
  if (mine) mine.busy = true;
  const handle = ({ data }: MessageEvent<EngineUpdate | EngineFailure | EngineReady | EngineStarted | EngineFinishing>) => {
    if (live && "positions" in data) {
      // The relax after a drag on the finished layout: drawn as progress is
      shown = data.positions;
      paint ||= requestAnimationFrame(paintProgress);
      return;
    }
    if (!running) return;
    // The guard counts from the layout's start, as kosmeo's time limit does: building it takes seconds on a large graph
    if ("canDrag" in data) {
      canDrag = data.canDrag;
      return arm();
    }
    // kosmeo finishes the run: it always ends in a result or a failure, so the guard waits for it
    if ("finishing" in data) return clearTimeout(guard);
    if ("ready" in data) return arm(ENGINE_BUILD_MS);
    if ("refused" in data) {
      // The page refused WebAssembly after the request went: the request again, to the JS build's worker
      worker!.onmessage = null;
      worker!.removeEventListener("error", fallBack);
      worker = null;
      whenReady(mine!);
      return;
    }
    if ("error" in data) return refused(data);
    const arrived = clock();
    const update = data;
    if (!data.done) {
      if (detached || quiet) latest = data.positions;
      else {
        shown = data.positions;
        paint ||= requestAnimationFrame(paintProgress);
      }
      return;
    }
    // The final positions win over any progress still to be drawn: stop() would write that stale frame over them
    shown = null;
    const final = data.positions;
    const from = drawn;
    const tween = { ms: 0, frames: 0 };
    // From the frame on screen to the final positions over engineTween.ms, eased, when a frame was drawn (none is under
    // reduced motion, which holds the run): kosmeo's result moves nodes past its last frame. A stop on the way writes
    // the final positions (latest)
    if (from && from.length === final.length && engineTween.ms > 0 && graph.order <= engineTween.maxNodes && !prefersReducedMotion()) {
      latest = final;
      const start = performance.now();
      const between = new Float32Array(final.length);
      const step = () => {
        const t = Math.min(1, (performance.now() - start) / engineTween.ms);
        if (t >= 1) {
          paint = 0;
          tween.ms = performance.now() - start;
          return finish();
        }
        const eased = 1 - (1 - t) ** 3;
        for (let i = 0; i < final.length; i++) between[i] = from[i] + (final[i] - from[i]) * eased;
        write(between);
        tween.frames++;
        paint = requestAnimationFrame(step);
      };
      cancelAnimationFrame(paint);
      paint = requestAnimationFrame(step);
    } else finish();
    function finish() {
      const t0 = performance.now();
      latest = null;
      write(final);
      stoppedEarly = update.stopped ?? null;
      went = ranOf(update, sentPreset);
      if (layers && update.layers) layers.onLayers(update.layers);
      const now = performance.now();
      const t = update.timing;
      if (t) {
        timing = lastEngineTiming = {
          backend: t.backend,
          prepare,
          // Waiting for a ready worker (its code loading and starting, unless warm), then the request's trip
          start: ready - (called + prepare) + (t.received - posted),
          trip: t.received - posted,
          init: t.init,
          setup: t.setup,
          steps: t.steps,
          progress: t.progress,
          result: t.result,
          output: arrived - t.sent,
          apply: now - t0,
          applyProgress,
          smoothing: { ...smoothing },
          tween: { ...tween },
          total: now - called,
          lead: mine ? Math.max(0, called - mine.boot.spawned) : 0,
          chunk: mine ? (mine.boot.chunk ?? 0) - mine.boot.spawned : 0,
          boot: mine ? (mine.boot.ready ?? 0) - (mine.boot.chunk ?? 0) : 0,
          loaded: mine ? (mine.boot.loaded ?? mine.boot.ready ?? 0) - called : 0,
          calledAt: called,
          appliedAt: now,
        };
        // A run that fell back timed classic, not the preset asked for
        if (plain) timing = null;
      }
      stop(true);
    }
  };
  let posted = 0;
  // The preset of the request sent last, for a refusal of it
  let sentPreset: string = preset;
  const send = (target: Worker, loaded: boolean) => {
    worker = target;
    ready = performance.now();
    target.addEventListener("error", fallBack);
    target.onmessage = handle;
    posted = clock();
    if (loaded) arm(ENGINE_BUILD_MS);
    else clearTimeout(guard);
    const { request, moved } = built ?? build();
    built = null;
    sentPreset = request.preset;
    target.postMessage(request, moved);
  };
  // Once its build has loaded: the slot's worker when this run started it, or the JS build's after a refusal
  const whenReady = (mine: EngineSlot) =>
    mine.worker.then(
      (loaded) => {
        // Stopped, or failed over, while the worker started
        if (slot !== mine || !running || worker) return;
        if (mine.failed) return fallBack();
        send(loaded, true);
      },
      () => {
        if (slot === mine) fallBack();
      },
    );
  // A worker already there takes the request at once, its build loaded or not (the request waits in it until it is):
  // this thread may be busy past the call, with the view, before it hears that the build loaded
  if (!mine) fallBack();
  else if (mine.boot.live && !mine.failed) send(mine.boot.live, mine.boot.ready !== undefined);
  else whenReady(mine);
  // To the engine that runs this layout, or keeps it done; nothing where kosmeo doesn't drag it
  const control = (id: string, message: (i: number) => EngineControl) => {
    const i = index.get(id);
    if (i === undefined || !canDrag || !worker || (!running && !live)) return false;
    worker.postMessage(message(i));
    return true;
  };
  return {
    isRunning: () => running,
    stop: () => {
      if (!live) return stop();
      live = false;
      holding.clear();
      end(true);
    },
    canDrag: () => canDrag,
    drag: (id, x, y) => void (control(id, (i) => ({ drag: i, x, y })) && holding.add(index.get(id)!)),
    release: (id, unpin = false) => {
      if (control(id, (i) => ({ release: i, unpin })) && unpin) holding.delete(index.get(id)!);
    },
    timing: () => timing,
    stopped: () => stoppedEarly,
    ran: (at) => went && { ...went, ms: at - called },
    reveal: () => {
      quiet = false;
      // The newest progress so far, drawn with the next one
      if (!detached && latest) [shown, latest] = [latest, null];
    },
  };
}

/**
 * kosmeo's push apart after a run. Unset is kosmeo's own default, which with a frame is no push (the layout only
 * shaped to fill it); the demo's &project= and &pushcap= set them for one page, so comparison runs need only a flag.
 */
export const enginePush: { project?: boolean; pushCap?: number } = {};

/**
 * A kosmeo run's progress on screen. Above `maxNodes` nodes it shows none, only its final positions. Above `everyAbove`
 * nodes it shows one frame per `everyMs` at most, and above `fewAbove` one per `fewMs`: each frame costs the main thread
 * a write of every position and a redraw (at 9,001 nodes about 430 ms in all when every frame was drawn, 50 ms at one
 * per 250 ms). Below 20,000 nodes one per 100 ms: at 9,001 nodes the last frame then lands nearer the end, and the
 * final swap's jump after kosmeo's turn and stretch fell 55 to 65% (84 to 31 px mean) for a call to drawn within the
 * runs' spread (median 772 to 808 ms); at 20,000 nodes almost no frame is drawn either way. The demo's &progressmax=,
 * &progressevery= and &progressms= set them.
 */
export const engineProgress = { maxNodes: Infinity, everyAbove: 1000, everyMs: 100, fewAbove: 19_999, fewMs: 250 };

/**
 * The final tween: kosmeo's result moves nodes past its last progress frame (9 to 117 px mean on a 1440 by 900 view
 * after its turn and stretch, measured), so the view eases from the frame on screen to the final positions over `ms`
 * (0: none), on graphs of up to `maxNodes` nodes. Above, a write of every position costs 30 to 60 ms a frame, so a
 * tween would draw 2 or 3 steps and end past 900 ms at 9,001 nodes: the final positions are swapped in. Never under
 * reduced motion. The demo's &tweenms= sets `ms`.
 */
export const engineTween = { ms: 160, maxNodes: 5000 };

/**
 * Whether a kosmeo run starts before the renderer takes the graph (GraphView), and how long the renderer then waits for
 * it before taking the graph in: done in time, the graph is drawn once, at its final positions, without a second full
 * refresh. "auto" waits when kosmeo's predicted remaining time is under a full refresh's predicted cost; a number is a
 * fixed budget in ms (0: never wait). The demo's &earlystart=0 and &swapwait= set them.
 */
export const engineStart: { early: boolean; waitMs: "auto" | number } = { early: true, waitMs: "auto" };

/** One seed for every layout, so a graph comes out the same each time. */
const ENGINE_SEED = 7;

/** Under reduced motion, a held layout shows the layout note only above this size: a smaller graph is done first. */
export const LAYOUT_NOTE_ABOVE = 1000;

/**
 * How the view lays a graph out: `iterations` 0 places it at once (circular, random, given, or an edit), null runs
 * kosmeo; `hold` keeps the stage hidden until the run stops (reduced motion).
 */
export interface LayoutPlan {
  iterations: number | null;
  hold: boolean;
}
