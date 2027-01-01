// The page's side: run.ts bundles this into a blank page and calls `bench` with a cell.
import { cell, type Spec } from "./cell.ts";

// Every module's memory, for its size at the end of the run (a WebAssembly memory never shrinks)
const memories = new Set<WebAssembly.Memory>();
const keep = (instance: WebAssembly.Instance) => {
  for (const value of Object.values(instance.exports)) if (value instanceof WebAssembly.Memory) memories.add(value);
};
for (const name of ["instantiate", "instantiateStreaming"] as const) {
  const real = WebAssembly[name] as (...args: any[]) => Promise<any>;
  (WebAssembly as any)[name] = async (...args: any[]) => {
    const result = await real(...args);
    keep(result.instance ?? result);
    return result;
  };
}

(globalThis as any).bench = async (file: string, spec: Spec) => {
  const { nodes, edges, groups } = await (await fetch(file)).json();
  const { positions, ...timed } = await cell({ nodes, edges: Uint32Array.from(edges), groups }, spec);
  const megabytes = (bytes: number) => bytes / 2 ** 20;
  return {
    ...timed,
    positions: positions.map((p) => Array.from(p)),
    wasmMb: megabytes([...memories].reduce((sum, memory) => sum + memory.buffer.byteLength, 0)),
    heapMb: megabytes((performance as any).memory?.usedJSHeapSize ?? 0),
  };
};
