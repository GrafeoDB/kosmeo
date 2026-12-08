// kosmeo's WASM build in a worker: kosmeo_bg.wasm beside it, fetched and compiled as the worker starts; a page without
// 'wasm-unsafe-eval' refuses it
import init, { Layout, Options } from "kosmeo/asset";
import { serve } from "./engine-run.js";

// The module's URL is the worker's name (engine-wasm.ts)
serve(() => init({ module_or_path: self.name }), Layout, Options, "wasm");
