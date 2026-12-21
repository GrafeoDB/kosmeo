// kosmeo's WASM build in a worker: kosmeo_bg.wasm beside kosmeo/asset's glue, fetched and compiled as the worker starts;
// a page without 'wasm-unsafe-eval' refuses it
import init, { Layout, Options } from "kosmeo/asset";
import { serve } from "./engine-run.js";

serve(() => init(), Layout, Options, "wasm");
