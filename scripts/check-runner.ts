// Checks runLayout, the package's runner, on one entry: the final result is the bytes of a direct run (create, step to
// done, result()) for classic, multilevel, stress, tree and circle at sliceMs 0.1, 6 and 100; an abort mid-run, an
// abort before start, a refusal at create and an error in onFrame reject and leave no run alive; resumeFrom on classic
// keeps the first resumed frame within moveKind "change"'s cap; frames come at least frameMs apart except at a level
// change, and frames: false gives none; a stop resolves early with a clean result reported as stopped; place "new" frames keep the kept nodes still and the new ones at the anchor;
// a live drag through a Layout after done and through `control` mid-run.
// Runs are counted by spying on Layout.prototype's step and free: every run that stepped must have been freed, its
// pointer cleared. Run after build-wasm: node scripts/check-runner.ts [ENTRY], ENTRY `crates/bindings/wasm/pkg/index.js`
// unless given (`wasm.js`, `js/index.js` and `asset/index.js` are the others).
import { existsSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [entry = "crates/bindings/wasm/pkg/index.js"] = process.argv.slice(2);
const kosmeo = await import(pathToFileURL(resolve(entry)).href);
const failures: string[] = [];
const expect = (what: string, ok: boolean): void => {
  console.log(`${ok ? "ok  " : "FAIL"}  ${what}`);
  if (!ok) failures.push(what);
};
const settle = (promise: Promise<unknown>): Promise<{ value?: any; error?: any }> =>
  promise.then((value) => ({ value }), (error) => ({ error }));

// The main entry binds its classes in init() (its Layout is unset before): before, runLayout rejects and says so
if (kosmeo.Layout === undefined) {
  const early = await settle(kosmeo.runLayout(2, new Uint32Array([0, 1]), undefined));
  expect("before init() the main entry's runLayout rejects, naming init()", /init\(\)/.test(String(early.error?.message)));
}
// kosmeo/asset fetches the .wasm beside it, which Node's fetch can't do from a file: URL: hand it a Response with
// the wrong MIME type, as a misconfigured server sends, so init() must take the arrayBuffer() fallback
const wasmFile = join(dirname(resolve(entry)), "kosmeo_bg.wasm");
if (existsSync(wasmFile)) {
  const warn = console.warn;
  let fellBack = false;
  console.warn = (message: unknown) => {
    fellBack ||= /application\/wasm/.test(String(message));
  };
  try {
    await kosmeo.default({ module_or_path: new Response(readFileSync(wasmFile), { headers: { "content-type": "application/octet-stream" } }) });
  } finally {
    console.warn = warn;
  }
  expect("asset: a .wasm served as application/octet-stream loads through the arrayBuffer() fallback", fellBack);
} else {
  await kosmeo.default();
}
const { Layout, Options, runLayout, isKosmeoError } = kosmeo;

const stepped = new Set<any>();
const freed = new Set<any>();
const { step, free } = Layout.prototype;
Layout.prototype.step = function (n: number): boolean {
  stepped.add(this);
  return step.call(this, n);
};
Layout.prototype.free = function (): void {
  freed.add(this);
  free.call(this);
};
// Runs that stepped and were not freed, or whose Rust object is still there (wasm-bindgen clears the pointer on free)
const live = (): number => [...stepped].filter((run) => !freed.has(run) || run.__wbg_ptr !== 0).length;

// A ring with chords: connected, crossings to remove
const graph = (n: number): Uint32Array =>
  new Uint32Array(Array.from({ length: n }, (_, v) => [v, (v + 1) % n, v, (v * 7 + 3) % n]).flat());
const options = (preset: string): any => {
  const o = new Options();
  o.preset = preset;
  return o;
};
const hex = (a: ArrayLike<number> & { buffer: ArrayBuffer; byteOffset: number; byteLength: number }): string =>
  Buffer.from(new Uint8Array(a.buffer, a.byteOffset, a.byteLength)).toString("hex");
// Everything the result carries, the typed arrays as their bytes
const print = (r: any): string =>
  JSON.stringify({
    positions: hex(r.positions),
    crossings: r.crossings,
    clash: r.clash,
    angularResolution: r.angularResolution,
    spread: r.spread,
    partial: r.partial,
    missed: r.missed,
    layer: hex(r.layer),
    opacity: hex(r.opacity),
    derived: hex(r.derived),
    groupBounds: hex(r.groupBounds),
    group: r.group && hex(r.group),
    drawnAs: r.drawnAs,
    drawnReason: r.drawnReason,
    // Where it ran is the one thing a runLayout may report otherwise than a direct run
    chosen: { ...r.chosen, device: undefined, deviceReason: undefined },
    hidden: r.hidden,
    hideCandidates: r.hideCandidates,
    hiddenTypes: r.hiddenTypes,
  });
const direct = (n: number, edges: Uint32Array, o: any): string => {
  const run = new Layout(n, edges, o);
  while (!run.step(1000)) {}
  const result = run.result();
  run.free();
  const text = print(result);
  result.free();
  return text;
};

// a. The final bytes of a direct run, at every slice length; the done run is freed
for (const [preset, n] of [["classic", 300], ["multilevel", 300], ["stress", 60], ["tree", 60], ["circle", 60]] as const) {
  const edges = graph(n);
  const o = options(preset);
  const want = direct(n, edges, o);
  for (const sliceMs of [0.1, 6, 100]) {
    const before = stepped.size;
    let frames = 0;
    const result = await runLayout(n, edges, o, { sliceMs, frameMs: 10, onFrame: () => frames++ });
    const same = print(result) === want;
    result.free();
    expect(`a. ${preset} at sliceMs ${sliceMs}: the direct run's bytes (${frames} frames)`, same);
    expect(`b. ${preset} at sliceMs ${sliceMs}: the done run is freed`, stepped.size === before + 1 && live() === 0);
  }
}

// A level taken out and given up on: the run lays it out itself, to the same bytes
for (const axes of [2, 3]) {
  const edges = graph(1000);
  const o = Object.assign(options("classic"), { dimensions: axes });
  const run = new Layout(1000, edges, o);
  let levels = 0;
  let shaped = true;
  do {
    const words = run.takeLevel(0);
    if (words) {
      levels++;
      const [nodes, entries, pulls, constants] = words;
      const head = 5 + constants;
      shaped &&= words[4] === axes && words.length === head + (nodes + 1) + entries + pulls + (3 + axes) * nodes && words[head + nodes] === entries;
      run.levelFrame(new Int32Array(axes * nodes), new Uint32Array([9, 0]));
      run.giveLevel(new Uint32Array(5));
    }
  } while (!run.step(1));
  const result = run.result();
  run.free();
  expect(`takeLevel hands out classic's levels in ${axes}D (${levels}), whole`, levels > 1 && shaped);
  expect(`a level taken in ${axes}D and never given back is laid out here, to the same bytes`, print(result) === direct(1000, edges, o));
  result.free();
}
{
  const tree = new Layout(60, graph(60), options("tree"));
  expect("a placed layout hands out no level", tree.takeLevel(0) === undefined);
  tree.free();
}

// b. Abort mid-run: at the frame after 40 iterations
{
  const controller = new AbortController();
  let at: any;
  let after = 0;
  const outcome = await settle(
    runLayout(3000, graph(3000), options("classic"), {
      frameMs: 0,
      signal: controller.signal,
      onFrame: ({ progress }: any) => {
        if (at) after++;
        else if (progress.iterations >= 40) {
          at = progress;
          controller.abort();
        }
      },
    }),
  );
  const e = outcome.error;
  expect(
    `b. an abort mid-run (iteration ${at?.iterations} of about ${at?.expectedIterations}) rejects with a DOMException named AbortError`,
    e instanceof DOMException && e.name === "AbortError" && at.fraction < 1 && after === 0,
  );
  expect("b. the aborted run is freed", live() === 0);
}
// An abort from a timer, between slices
{
  const controller = new AbortController();
  setTimeout(() => controller.abort(), 15);
  const outcome = await settle(runLayout(5000, graph(5000), options("classic"), { sliceMs: 2, signal: controller.signal }));
  expect("b. an abort from a timer rejects with AbortError, the run freed", outcome.error?.name === "AbortError" && live() === 0);
}
// A stop from a timer: resolves with the finished result of the work done, reported as stopped, the run freed
{
  const controller = new AbortController();
  setTimeout(() => controller.abort(), 30);
  const outcome = await settle(runLayout(300, graph(300), options("kosmeo"), { sliceMs: 2, stop: controller.signal }));
  const stopped = outcome.value?.chosen?.stopped;
  expect(
    "b. a stop resolves with a clean result, chosen.stopped { early, fraction } below 1, the run freed",
    stopped?.early === true && stopped.fraction > 0 && stopped.fraction < 1 && outcome.value.clash === 0 && live() === 0,
  );
  outcome.value?.free();
}
// An abort before start: rejects before a timer turn, and no run is created
{
  const before = stepped.size;
  const late = new Promise((done) => setTimeout(() => done("late"), 0));
  const first = await Promise.race([settle(runLayout(30, graph(30), options("classic"), { signal: AbortSignal.abort() })), late]);
  expect(
    "b. an abort before start rejects at once with AbortError, creating no run",
    first !== "late" && (first as any).error?.name === "AbortError" && stepped.size === before,
  );
}
// Refusals at create: the KosmeoError, before any frame, no run left
for (const [what, n, edges, preset, resumeFrom, code] of [
  ["an edge past the node count", 3, new Uint32Array([0, 5]), "classic", undefined, "EdgeOutOfRange"],
  // previous without pins: multilevel in the plane and stress take it only with pinned
  ["resumeFrom on multilevel", 30, graph(30), "multilevel", new Float32Array(60), "Unsupported"],
  ["resumeFrom on stress", 30, graph(30), "stress", new Float32Array(60), "Unsupported"],
  ["resumeFrom on tree", 30, graph(30), "tree", new Float32Array(60), "Unsupported"],
] as const) {
  const before = stepped.size;
  let frames = 0;
  const o = options(preset);
  const outcome = await settle(runLayout(n, edges, o, { resumeFrom, onFrame: () => frames++ }));
  expect(
    `b. ${what} rejects with the ${code} KosmeoError before any frame, no run left`,
    isKosmeoError(outcome.error) && outcome.error.code === code && frames === 0 && stepped.size === before && live() === 0,
  );
  expect(`b. ${what}: the caller's options keep no previous`, o.previous === undefined);
}
// device: Node has no WebGPU, so "gpu" is refused, on a layout that never runs there too, and "auto" says why
for (const preset of ["classic", "layered"]) {
  const o = options(preset);
  o.device = "gpu";
  const before = freed.size;
  const outcome = await settle(runLayout(30, graph(30), o));
  expect(
    `b. device "gpu" on ${preset} rejects with the Unsupported KosmeoError, its run freed`,
    isKosmeoError(outcome.error) && outcome.error.code === "Unsupported" && outcome.error.detail.option === "device" &&
      outcome.error.detail.layout === preset && freed.size === before + 1,
  );
  expect(`b. device "gpu" on ${preset}: the caller's options are as they came`, o.device === "gpu");
}
// The options may be freed, and the control read, once runLayout has been called
{
  const o = options("classic");
  o.device = "gpu";
  const control: any = {};
  const run = settle(runLayout(30, graph(30), o, { control }));
  o.free();
  expect('b. device "gpu": the control is filled at the call', control.canDrag === true);
  const { error } = await run;
  expect('b. device "gpu" with options freed after the call is still Unsupported', isKosmeoError(error) && error.code === "Unsupported");
}
// An abort while the GPU opens is an abort, whatever the GPU said
{
  const o = options("classic"), abort = new AbortController(), before = freed.size;
  o.device = "gpu";
  const run = settle(runLayout(30, graph(30), o, { signal: abort.signal }));
  abort.abort();
  const { error } = await run;
  expect('b. device "gpu" aborted while the GPU opens rejects with AbortError, its run freed', error?.name === "AbortError" && freed.size === before + 1);
}
for (const [preset, n, device, reason] of [
  ["classic", 300, undefined, "size"],
  ["classic", 2999, "auto", "size"],
  ["classic", 3000, "auto", "unavailable"],
  ["classic", 3000, "cpu", "asked"],
  ["tree", 3000, "auto", "unsupported"],
] as const) {
  const o = options(preset);
  o.device = device;
  const result = await runLayout(n, graph(n), o);
  const { device: ran, deviceReason } = result.chosen;
  result.free();
  expect(`b. ${preset} of ${n} nodes under device ${device}: the CPU, ${reason}`, ran === "cpu" && deviceReason === reason);
}
// A sliceMs that would never yield is refused before a run is created
for (const sliceMs of [Number.NaN, Number.POSITIVE_INFINITY]) {
  const before = stepped.size;
  const outcome = await settle(runLayout(30, graph(30), options("classic"), { sliceMs }));
  expect(
    `b. sliceMs ${sliceMs} rejects with an InvalidOption KosmeoError, creating no run`,
    isKosmeoError(outcome.error) && outcome.error.code === "InvalidOption" && outcome.error.detail.option === "sliceMs" &&
      stepped.size === before,
  );
}
// An error thrown by onFrame rejects with it, the run freed
{
  const boom = new Error("boom");
  const outcome = await settle(runLayout(300, graph(300), options("classic"), { onFrame: () => { throw boom; } }));
  expect("b. an error in onFrame rejects with it, the run freed", outcome.error === boom && live() === 0);
}

// c. Resume on classic: the first resumed frame moves at most 0.5 edge lengths on average from resumeFrom, the edge
// length measured on resumeFrom as the warm start measures it
{
  const n = 500;
  const edges = graph(n);
  const o = options("classic");
  // A frame halfway through the cold run's frames, one per iteration
  const cold: Float32Array[] = [];
  (await runLayout(n, edges, o, { frameMs: 0, onFrame: ({ positions }: any) => cold.push(positions) })).free();
  const mid = cold[cold.length >> 1];
  const resumed = new AbortController();
  let first: Float32Array | undefined;
  await settle(
    runLayout(n, edges, o, {
      frameMs: 0,
      resumeFrom: mid,
      signal: resumed.signal,
      onFrame: ({ positions }: any) => {
        first ??= positions;
        resumed.abort();
      },
    }),
  );
  const at = (p: Float32Array, v: number): [number, number] => [p[2 * v], p[2 * v + 1]];
  let length = 0;
  for (let e = 0; e < edges.length; e += 2) {
    const [a, b] = [at(mid, edges[e]), at(mid, edges[e + 1])];
    length += Math.hypot(a[0] - b[0], a[1] - b[1]);
  }
  length /= edges.length / 2;
  let move = 0;
  for (let v = 0; v < n; v++) {
    const [a, b] = [at(mid, v), at(first!, v)];
    move += Math.hypot(a[0] - b[0], a[1] - b[1]);
  }
  const ratio = move / n / length;
  expect(
    `c. from frame ${cold.length >> 1} of ${cold.length}, the first resumed frame moved ${ratio.toFixed(4)} edge lengths on average (cap 0.5)`,
    first !== undefined && ratio <= 0.5 + 1e-4,
  );
  expect("c. the caller's options are as they came", o.previous === undefined && o.pinned === undefined && o.preset === "classic");
  expect("c. both runs freed", live() === 0);
}

// d. Cadence: frames at least frameMs apart except at a level change; frames: false gives no calls and the same bytes
{
  const n = 5000;
  const edges = graph(n);
  const frameMs = 25;
  const seen: [number, number][] = [];
  const shown = await runLayout(n, edges, options("classic"), {
    frameMs,
    onFrame: ({ progress }: any) => seen.push([performance.now(), progress.level]),
  });
  const gaps = seen.slice(1).map(([t, level], i) => ({ gap: t - seen[i][0], change: level !== seen[i][1] }));
  const plain = gaps.filter((g) => !g.change).map((g) => g.gap);
  const changes = gaps.length - plain.length;
  expect(
    `d. ${seen.length} frames, ${changes} at a level change, the others at least ${frameMs} ms apart (least ${Math.min(...plain).toFixed(1)} ms)`,
    seen.length > 2 && changes > 0 && plain.every((gap) => gap >= frameMs),
  );
  let calls = 0;
  const quiet = await runLayout(n, edges, options("classic"), { frames: false, frameMs: 0, onFrame: () => calls++ });
  expect("d. frames: false makes no onFrame call, and gives the same bytes", calls === 0 && print(quiet) === print(shown));
  shown.free();
  quiet.free();
  expect("d. both runs freed", live() === 0);
}

// e. place "new": every frame shows the kept nodes bit for bit and the new ones at the anchor; the result places them
{
  const n = 300;
  const edges = graph(n);
  const kept = await runLayout(n, edges, options("classic"), {});
  const previous = new Float32Array(2 * (n + 30)).fill(Number.NaN);
  previous.set(kept.positions);
  kept.free();
  const grown = new Uint32Array([...edges, ...Array.from({ length: 30 }, (_, i) => [0, n + i]).flat()]);
  const o = options("classic");
  o.previous = previous;
  o.anchor = 0;
  o.place = "new";
  const shown: Float32Array[] = [];
  const result = await runLayout(n + 30, grown, o, { frameMs: 0, onFrame: ({ positions }: any) => shown.push(positions) });
  const still = (p: Float32Array): boolean => p.slice(0, 2 * n).every((x, i) => Object.is(x, previous[i]));
  const atAnchor = (p: Float32Array): boolean =>
    Array.from({ length: 30 }, (_, i) => n + i).every((v) => p[2 * v] === previous[0] && p[2 * v + 1] === previous[1]);
  expect(
    `e. place "new": ${shown.length} frames keep every kept node still and show the new ones at the anchor`,
    shown.length > 0 && shown.every((p) => still(p) && atAnchor(p)),
  );
  expect('e. the result keeps the kept nodes and places the new ones', still(result.positions) && !atAnchor(result.positions));
  const nulled = await settle(runLayout(n + 30, grown, o, { resumeFrom: null }));
  expect("e. resumeFrom null is no resume: the caller's previous applies, the same bytes", nulled.value && print(nulled.value) === print(result));
  nulled.value?.free();
  result.free();
  expect("e. both runs freed", live() === 0);
}

// f. Live drag: a direct Layout drags after done and the done result holds the node; tree refuses; runLayout's
// control holds a node mid-run from the next frame and throws InvalidState once the run is freed
{
  const n = 300;
  const edges = graph(n);
  const run = new Layout(n, edges, options("classic"));
  expect("f. classic reports canDrag", run.canDrag === true);
  while (!run.step(1000)) {}
  const first = run.result();
  const target = [first.positions[0] + 40, first.positions[1]];
  first.free();
  run.drag(0, target[0], target[1]);
  const reopened = !run.step(1) && run.progress().fraction === 1;
  while (!run.step(1000)) {}
  const held = run.result();
  expect("f. a drag after done reopens with fraction 1 and the result holds the node", reopened && held.positions[0] === Math.fround(target[0]) && held.chosen.drag === true);
  held.free();
  run.free();
  const tree = new Layout(n, edges, options("tree"));
  const refused = (() => {
    try {
      tree.drag(0, 1, 1);
      return null;
    } catch (error) {
      return error;
    }
  })();
  expect("f. tree reports canDrag false and drag throws Unsupported", tree.canDrag === false && isKosmeoError(refused) && refused.code === "Unsupported");
  tree.free();
  const control: any = {};
  let heldInFrame = false;
  let dragged = false;
  const result = await runLayout(n, edges, options("classic"), {
    sliceMs: 0.1,
    frameMs: 0,
    control,
    onFrame: ({ positions }: any) => {
      if (dragged) heldInFrame ||= positions[2 * 5] === Math.fround(123.5) && positions[2 * 5 + 1] === Math.fround(-7.25);
      if (!dragged && control.canDrag) {
        control.drag(5, 123.5, -7.25);
        dragged = true;
      }
    },
  });
  expect("f. runLayout control: a drag mid-run holds the node in the next frame and in the result", heldInFrame && result.positions[10] === Math.fround(123.5));
  result.free();
  const after = (() => {
    try {
      control.drag(5, 0, 0);
      return null;
    } catch (error) {
      return error;
    }
  })();
  expect("f. control throws InvalidState once the run is freed", after?.code === "InvalidState");
  // A control that refuses `drag` fails the run before any step: the run is still freed, and `release` still closed
  const fixed: any = Object.defineProperty({}, "drag", { value: null, enumerable: true });
  const freedBefore = freed.size;
  const refusal = await runLayout(n, edges, options("classic"), { control: fixed }).then(
    () => null,
    (error: any) => error,
  );
  const released = (() => {
    try {
      fixed.release(5, true);
      return null;
    } catch (error) {
      return error;
    }
  })();
  expect(
    "f. a control that refuses drag rejects the run, frees it, and still closes release",
    refusal instanceof TypeError &&
      freed.size === freedBefore + 1 &&
      [...freed].every((run) => run.__wbg_ptr === 0) &&
      released?.code === "InvalidState",
  );
  expect("f. every run freed", live() === 0);
}

if (failures.length) {
  console.error(`FAIL: ${failures.length} check(s) on ${entry}`);
  process.exit(1);
}
console.log(`ok: runLayout on ${entry}`);
