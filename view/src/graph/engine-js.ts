// kosmeo's plain-JS build, for a page that refuses WebAssembly: about 2.5 MB, so it is the app's choice. Importing
// kosmeo-view/js-engine registers it here; without that import nothing in an app's build names it, and a page that
// refuses WebAssembly gets NO_JS_ENGINE from the views instead of a layout
import type { Layout, Options } from "kosmeo/wasm";

/** What a build gives the main thread's stand-in: its init and its classes. */
export type KosmeoBuild = { default(): Promise<unknown>; Layout: typeof Layout; Options: typeof Options };

export const NO_JS_ENGINE =
  'This page refuses WebAssembly, and kosmeo\'s plain-JS engine is not loaded: import "kosmeo-view/js-engine" once to lay out here';

let registered: { Worker: new () => Worker; load(): Promise<KosmeoBuild> } | null = null;

/** Called by kosmeo-view/js-engine: the JS build's worker, and the build itself for the main thread. */
export function registerJsEngine(engine: { Worker: new () => Worker; load(): Promise<KosmeoBuild> }): void {
  registered = engine;
}

/** The JS build for the main thread; rejects with NO_JS_ENGINE without kosmeo-view/js-engine. */
export const loadJsBuild = (): Promise<KosmeoBuild> => (registered ? registered.load() : Promise.reject(new Error(NO_JS_ENGINE)));

// The JS build's worker, as engine-wasm.ts's; throws NO_JS_ENGINE without kosmeo-view/js-engine
const Engine = function () {
  if (!registered) throw new Error(NO_JS_ENGINE);
  return new registered.Worker();
} as unknown as new () => Worker;
export default Engine;
