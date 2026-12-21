// A kosmeo 3D layout (a 3D name such as ball, or a 2D preset with a 3D form such as classic) laid out by kosmeo: one
// run on its own engine worker (the WASM build, or the JS one where the page refuses WebAssembly and the app imported
// kosmeo-view/js-engine), or on this thread where the page has no workers or refuses them, as the 2D engine does.
import EngineJs from "../graph/engine-js.js";
import EngineWasm from "../graph/engine-wasm.js";
import { MainThreadEngine } from "../graph/engine-main.js";
import type { EngineFailure, EngineFinishing, EngineReady, EngineRequest, EngineStarted, EngineUpdate } from "../graph/engine-run.js";

type Engine = {
  onmessage: ((event: { data: EngineUpdate | EngineFailure | EngineReady | EngineStarted | EngineFinishing }) => void) | null;
  postMessage(request: EngineRequest): void;
  terminate(): void;
};

/**
 * Runs `request` once: `onUpdate` with each frame (3 floats per node), the last one done, or `onRefused` once with
 * kosmeo's refusal (a name or graph this build doesn't lay out in 3D). stop() ends the run; nothing more is said.
 */
export function startKosmeo3d(request: EngineRequest, onUpdate: (update: EngineUpdate) => void, onRefused: (failure: EngineFailure) => void): { stop(): void } {
  let engine: Engine | null = null;
  let build: "wasm" | "js" | "here" = "here";
  let stopped = false;
  const stop = () => {
    stopped = true;
    engine?.terminate();
  };
  const refuse = (failure: EngineFailure) => {
    stop();
    onRefused(failure);
  };
  const start = (next: "wasm" | "js" | "here") => {
    engine?.terminate();
    if (stopped) return;
    build = next;
    let own: Engine;
    try {
      if (next === "here") throw new Error("no worker");
      const worker = new (next === "wasm" ? EngineWasm : EngineJs)();
      // Its code did not load, or the page refused the worker: the same request on this thread
      worker.addEventListener("error", () => engine === own && !stopped && start("here"), { once: true });
      own = worker as unknown as Engine;
    } catch {
      build = "here";
      own = new MainThreadEngine() as unknown as Engine;
    }
    engine = own;
    own.onmessage = ({ data }) => {
      if (stopped || engine !== own) return;
      // kosmeo drags no 3D layout, and this run has no guard to hold while it finishes
      if ("ready" in data || "canDrag" in data || "finishing" in data) return;
      // The page refused WebAssembly: the JS build, whose own refusal ends the run
      if ("refused" in data) return build === "wasm" ? start("js") : refuse({ error: data.refused });
      if ("error" in data) return refuse(data);
      onUpdate(data);
      if (data.done) stop();
    };
    // Not transferred: the JS build's worker or this thread may need the request again
    own.postMessage(request);
  };
  start(typeof Worker === "function" ? "wasm" : "here");
  return { stop };
}
