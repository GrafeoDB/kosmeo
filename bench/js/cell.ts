// Times one cell: one library on one graph, in a fresh process or page. The first run is the cold one; then one warm
// run per seed. With a budget the library gets the iterations that fill that time instead of its own stop.
import { LIBRARIES, type Graph } from "./layouts.ts";

export interface Spec {
  library: string;
  dims: 2 | 3;
  repeats: number;
  /** Stop repeating once this many milliseconds are spent; at least one warm run unless the cold one spent them. */
  enoughMs: number;
  /** Matched time: the milliseconds to fill. */
  budgetMs?: number;
}
export interface Timed {
  loadMs: number;
  coldMs?: number;
  warmMs: number[];
  iterations?: number;
  positions: Float32Array[];
}

/** The calibration stops once a run is this close to the budget, or after this many tries. */
const CLOSE = 0.05;
const TRIES = 6;

export async function cell(graph: Graph, spec: Spec): Promise<Timed> {
  const { library, dims, repeats, enoughMs, budgetMs } = spec;
  const opened = performance.now();
  const make = await LIBRARIES[library].load(dims);
  const loadMs = performance.now() - opened;

  const once = async (seed: number, iterations?: number): Promise<[number, Float32Array]> => {
    const run = make(graph, seed, iterations);
    const clock = performance.now();
    await run.run();
    return [performance.now() - clock, run.positions()];
  };

  let iterations: number | undefined;
  let cold: [number, Float32Array] | undefined;
  if (budgetMs === undefined) {
    cold = await once(1);
  } else {
    iterations = 10;
    for (let i = 0; i < TRIES; i++) {
      const [ms] = await once(1, iterations);
      if (Math.abs(ms / budgetMs - 1) < CLOSE) break;
      // At most 8 times more at once: a first, cold run says little about the next
      iterations = Math.max(1, Math.round(iterations * Math.min(8, budgetMs / Math.max(ms, 0.01))));
    }
  }
  const warm: [number, Float32Array][] = [];
  let spent = cold?.[0] ?? 0;
  for (let seed = 1; seed <= repeats && spent < enoughMs; seed++) {
    warm.push(await once(seed, iterations));
    spent += warm.at(-1)![0];
  }
  return {
    loadMs,
    coldMs: cold?.[0],
    warmMs: warm.map(([ms]) => ms),
    iterations,
    // A run too long to repeat is scored on its cold one
    positions: (warm.length ? warm : [cold!]).map(([, positions]) => positions),
  };
}
