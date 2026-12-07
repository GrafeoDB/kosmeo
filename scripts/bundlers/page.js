// The page each bundler builds (and Node and Deno run as is): the `kosmeo` entry, loaded and laying out three nodes.
// It leaves its result on globalThis.kosmeoResult and prints it, for scripts/check-bundlers.ts.
import init, { Options, backend, runLayout } from "kosmeo";

await init();
const options = new Options();
options.preset = "classic";
const result = await runLayout(3, new Uint32Array([0, 1, 1, 2]), options);
globalThis.kosmeoResult = { backend: backend(), positions: Array.from(result.positions) };
console.log(JSON.stringify(globalThis.kosmeoResult));
