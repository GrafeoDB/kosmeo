// The engine's worker, from its own file beside this package's code: the browser fetches and compiles it off the main
// thread, and only when a layout first asks for it. The worker imports kosmeo/asset as a bare name, so an app's bundler
// builds it (new URL(..., import.meta.url)) from the app's own kosmeo: one kosmeo_bg.wasm, the main thread's
const Engine = function () {
  return new Worker(new URL("./engine-wasm.worker.ts", import.meta.url), { type: "module" });
} as unknown as new () => Worker;
export default Engine;
