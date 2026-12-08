// The engine's worker, from its own file beside this package's code: the browser fetches and compiles it off the main
// thread, and only when a layout first asks for it. An app's bundler emits that file (new URL(..., import.meta.url)),
// and kosmeo's WASM module beside it, named here because a bundler copies the worker as it is, without reading it. The
// worker takes the module's URL as its name, the one string a worker has from its start
const Engine = function () {
  const wasm = new URL("../../../node_modules/kosmeo/asset/kosmeo_bg.wasm?no-inline", import.meta.url).href;
  return new Worker(new URL("./engine-wasm.worker.ts", import.meta.url), { type: "module", name: wasm });
} as unknown as new () => Worker;
export default Engine;
