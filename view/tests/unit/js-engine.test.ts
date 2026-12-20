import { afterEach, beforeEach, expect, it, vi } from "vitest";

// kosmeo's plain-JS build, as kosmeo-view/js-engine loads it: a stand-in, for the 8 MB build is not needed here
vi.mock("kosmeo/js", () => ({ default: async () => {}, Layout: class {}, Options: class {} }));

// A page that refuses WebAssembly, as a CSP without 'wasm-unsafe-eval' does
beforeEach(() => {
  vi.resetModules();
  vi.stubGlobal("WebAssembly", {
    Module: class {
      constructor() {
        throw new Error("CompileError: WebAssembly refused");
      }
    },
  });
});
afterEach(() => vi.unstubAllGlobals());

/** The main thread's first answer to a request. */
async function firstAnswer(): Promise<unknown> {
  const { MainThreadEngine } = await import("../../src/graph/engine-main.js");
  const engine = new MainThreadEngine();
  const answer = new Promise((resolve) => (engine.onmessage = ({ data }) => (engine.terminate(), resolve(data))));
  engine.postMessage({ nodeCount: 2 } as never);
  return answer;
}

it("without kosmeo-view/js-engine, a page that refuses WebAssembly gets an error that says what to import", async () => {
  const { default: EngineJs, NO_JS_ENGINE } = await import("../../src/graph/engine-js.js");
  expect(() => new EngineJs()).toThrow(NO_JS_ENGINE);
  expect(await firstAnswer()).toEqual({ error: NO_JS_ENGINE });
  expect(NO_JS_ENGINE).toContain('import "kosmeo-view/js-engine"');
});

it("with kosmeo-view/js-engine, the main thread lays out on the JS build", async () => {
  await import("../../src/js-engine.js");
  expect(await firstAnswer()).toMatchObject({ ready: "js" });
});
