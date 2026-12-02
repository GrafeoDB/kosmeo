// Checks the package's main entry switches to the plain-JavaScript build where WebAssembly is refused (design
// section 13). A page whose Content-Security-Policy lacks 'wasm-unsafe-eval' rejects every compile with a
// CompileError; this stands that in, then expects init() to load the JS build, backend() to say so, and a layout to
// give the same positions as the WASM build. Run after build-wasm: node scripts/check-fallback.ts
const pkg = "../crates/bindings/wasm/pkg";
// wasm-bindgen's loader instantiates (from bytes, or streaming from a URL); compile stays, Node uses it internally
const real: Record<string, unknown> = Object.fromEntries(["instantiate", "instantiateStreaming"].map((k) => [k, WebAssembly[k]]));
const refuse = (): Promise<never> => Promise.reject(new WebAssembly.CompileError("WebAssembly.instantiate(): Wasm code generation disallowed by embedder"));
for (const key of Object.keys(real)) WebAssembly[key] = refuse;
const main = await import(`${pkg}/index.js`);
await main.default();
Object.assign(WebAssembly, real);
if (main.backend() !== "js") throw new Error(`expected the JS build where WebAssembly is refused, got ${main.backend()}`);

const wasm = await import(`${pkg}/kosmeo.js`);
await wasm.default();
const lay = ({ Layout, Options }: any): number[] => {
  const options = new Options();
  options.preset = "classic";
  const ring = new Uint32Array(Array.from({ length: 40 }, (_, v) => [v, (v + 1) % 40]).flat());
  const run = new Layout(40, ring, options);
  while (!run.step(100)) {}
  return Array.from(run.result().positions);
};
const [fromJs, fromWasm]: number[][] = [lay(main), lay(wasm)];
if (fromJs.length !== 80 || fromJs.some((x, i) => !Object.is(x, fromWasm[i]))) {
  throw new Error("the JS build's positions differ from the WASM build's");
}
console.log("ok: where WebAssembly is refused the main entry loads the JS build, with the same positions");
