// kosmeo-view/js-engine: kosmeo's plain-JS build (about 2.5 MB) for a page that refuses WebAssembly, a CSP without
// 'wasm-unsafe-eval' or a browser without it. Imported once anywhere in an app, it lets the views lay out there; a page
// that runs WebAssembly never loads it.
import type { KosmeoBuild } from "./graph/engine-js.js";
import { registerJsEngine } from "./graph/engine-js.js";

registerJsEngine({
  // Its own worker file, built by the app's bundler with kosmeo/js from the app's own kosmeo
  Worker: function () {
    return new Worker(new URL("./graph/engine-js.worker.ts", import.meta.url), { type: "module" });
  } as unknown as new () => Worker,
  load: () => import("kosmeo/js") as Promise<unknown> as Promise<KosmeoBuild>,
});
