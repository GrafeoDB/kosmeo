// The runner of the kosmeo package: runLayout drives a Layout in chunks of the engine's own unit, yields to the event
// loop between slices, posts frames, stops on an AbortSignal and ends early, with a result, on a stop signal. The clock is read here, between chunks; the engine
// reads none, so the final result is the same bytes as a direct create, step to done, result(), whatever the slicing.
// No DOM: the same loop runs on the main thread, in a Worker and in Node. Each entry binds it to its own classes
// (build_js.py writes them; this file is copied into the package as is).

// The energy engine's chunk is sized from the clock, which never changes the result (any chunking gives the same
// bytes): it starts at one annealing move, doubles up to ENERGY_MOVES while a chunk takes under a quarter of sliceMs,
// and falls back to one move when a chunk runs over sliceMs. So an expensive move (`kosmeo` near 1,000 nodes, 10.6 ms
// each in WASM) runs one per chunk, and cheap ones (`stress`, where one move per step costs 16 % more time than 16)
// are batched. A force engine's chunk is step(1), one iteration.
const ENERGY_MOVES = 16;

const aborted = () => new DOMException("the layout was aborted", "AbortError");

// Yields to the event loop: scheduler.yield where the host has it, else a MessageChannel message (no timer clamp),
// else setTimeout(0)
function pause() {
  if (typeof scheduler !== "undefined" && typeof scheduler.yield === "function") return scheduler.yield();
  if (typeof MessageChannel === "function") {
    return new Promise((resolve) => {
      const { port1, port2 } = new MessageChannel();
      port1.onmessage = () => {
        // Closed after use: an open port keeps Node's event loop alive
        port1.close();
        resolve();
      };
      port2.postMessage(null);
    });
  }
  return new Promise((resolve) => setTimeout(resolve, 0));
}

// A Layout with resumeFrom as its `previous` and no pins. The constructor copies the options, so they are set on the
// caller's object only for the call and put back after it: the caller's Options ends as it came.
function create(Layout, nodeCount, edges, options, resumeFrom) {
  if (resumeFrom == null) return new Layout(nodeCount, edges, options);
  const { previous, pinned } = options;
  try {
    options.previous = resumeFrom;
    options.pinned = undefined;
    return new Layout(nodeCount, edges, options);
  } finally {
    options.previous = previous;
    options.pinned = pinned;
  }
}

/**
 * runLayout bound to `classes()`, which returns the entry's Layout class (or throws when it isn't loaded yet).
 * The run is freed on done, abort and error; the LayoutResult it resolves to is the caller's to free, as with the
 * direct API.
 */
export function runner(classes) {
  return async function runLayout(nodeCount, edges, options, run = {}) {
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
    try {
      // A drag lands between chunks: from onFrame, or from the caller's handlers while the loop awaits pause(); inside
      // the try, so a control that refuses the fields still frees the run
      if (control) {
        control.canDrag = layout.canDrag;
        control.drag = (node, x, y) => layout.drag(node, x, y);
        control.release = (node, unpin) => layout.release(node, unpin);
      }
      const energy = layout.engine === "energy";
      let chunk = 1;
      const framing = frames && typeof onFrame === "function";
      let level = framing ? layout.progress().level : 0;
      let lastFrame = -Infinity;
      let slice = performance.now();
      // A layout placed at create is done at its first step: no loop, no frame
      for (;;) {
        // A stop ends the run where it stands: finish() takes its last scale step, and result() is the clean layout
        if (stop?.aborted) {
          layout.finish();
          break;
        }
        const began = performance.now();
        if (layout.step(chunk)) break;
        if (energy) {
          const took = performance.now() - began;
          if (took > sliceMs) chunk = 1;
          else if (took < sliceMs / 4) chunk = Math.min(chunk * 2, ENERGY_MOVES);
        }
        if (framing) {
          const progress = layout.progress();
          if (progress.level !== level || performance.now() - lastFrame >= frameMs) {
            level = progress.level;
            onFrame({ positions: layout.positions(), progress });
            // Read after the callback, so the next frame comes at least frameMs after this one returned
            lastFrame = performance.now();
          }
        }
        if (signal?.aborted) throw aborted();
        if (performance.now() - slice >= sliceMs) {
          await pause();
          if (signal?.aborted) throw aborted();
          slice = performance.now();
        }
      }
      return layout.result();
    } finally {
      const over = () => {
        throw Object.assign(new Error("the run is over: drag a finished layout with a Layout of your own"), {
          name: "KosmeoError",
          code: "InvalidState",
          detail: {},
        });
      };
      // Each handler on its own, and a control that refuses one never replaces the run's outcome
      if (control) {
        for (const name of ["drag", "release"]) {
          try {
            control[name] = over;
          } catch {}
        }
      }
      layout.free();
    }
  };
}
