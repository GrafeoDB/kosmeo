// Started only where the page refuses WebAssembly: kosmeo's plain-JS build, in its own worker file (as engine-wasm.ts)
const Engine = function () {
  return new Worker(new URL("./engine-js.worker.ts", import.meta.url), { type: "module" });
} as unknown as new () => Worker;
export default Engine;
