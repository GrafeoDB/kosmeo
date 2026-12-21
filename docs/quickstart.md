# Quickstart

kosmeo takes a graph as flat arrays (a node count and an edge list of `[from, to]` index pairs) plus a named preset. The same call works in Rust, the browser and Python.

## Rust

```bash
cargo add kosmeo
```

```rust
use kosmeo::{GraphInput, LayoutOptions, Preset};

let graph = GraphInput::new(3, vec![[0, 1], [1, 2]]);
let result = kosmeo::layout(&graph, &LayoutOptions::preset(Preset::Kosmeo))?;
// result.positions holds [x0, y0, x1, y1, x2, y2] for 2D
```

To drive the layout in steps (for animation or a time cap), use `create_layout` and call `step` yourself:

```rust
use kosmeo::{GraphInput, LayoutOptions, Preset};

let graph = GraphInput::new(3, vec![[0, 1], [1, 2]]);
let mut run = kosmeo::create_layout(&graph, &LayoutOptions::preset(Preset::Kosmeo))?;
while !run.step(100).done {
    draw(run.positions());
}
let result = run.result();
```

## JavaScript (browser, WebAssembly)

```bash
npm install kosmeo
```

```js
import init, { Layout, Options } from "kosmeo";

await init();
const options = new Options();
options.preset = "kosmeo";

const run = new Layout(3, new Uint32Array([0, 1, 1, 2]), options);
while (!run.step(100)) {
  postMessage(run.positions()); // draw progress from your worker
}
```

`runLayout` runs the same loop for you without blocking the page: it steps in small chunks, yields to the event loop every `sliceMs`, calls `onFrame` at most once per `frameMs` and at each level change of the force engine, and resolves to the result. An `AbortSignal` cancels it:

```js
import init, { Options, runLayout } from "kosmeo";

await init();
const options = new Options();
options.preset = "classic";
const cancel = new AbortController();
const result = await runLayout(nodeCount, edges, options, {
  onFrame: ({ positions, progress }) => draw(positions, progress.fraction),
  signal: cancel.signal,
});
draw(result.positions);
result.free();
```

In a worker it is the same call, with frames posted to the page; `frames: false` skips them (reduced motion), and a run started again with `resumeFrom` set to the last frame's positions continues `classic` from where the page shows it:

```js
// worker.js
import init, { Options, runLayout } from "kosmeo";

const ready = init();
let cancel;
onmessage = async ({ data: { nodeCount, edges, last } }) => {
  await ready;
  cancel?.abort();
  cancel = new AbortController();
  const options = new Options();
  options.preset = "classic";
  try {
    const result = await runLayout(nodeCount, edges, options, {
      onFrame: ({ positions }) => postMessage({ positions }, [positions.buffer]),
      signal: cancel.signal,
      resumeFrom: last,
    });
    postMessage({ done: result.positions });
    result.free();
  } catch (e) {
    if (e.name !== "AbortError") throw e;
  }
};
```

Pages that refuse WebAssembly still lay out: the `kosmeo` entry falls back to a plain-JavaScript build of the same engine when instantiating the module fails, with byte-identical positions. `backend()` reports `"wasm"` or `"js"` (`kosmeo/wasm` and `kosmeo/asset` report `"wasm"`), and `kosmeo/js` imports the JS build directly. JSR's `@kosmeo/kosmeo` has no fallback: its `kosmeo` entry is `kosmeo/wasm`, so such pages use `npm:kosmeo`.

The `kosmeo` and `kosmeo/wasm` entries carry the module inlined as base64, so Node, Deno and a page without a bundler have no file to resolve. In a bundler, `kosmeo` (and each engine's entry below) resolves through the package's `browser` condition to the asset form with the same JS fallback: the module is a separate file, `kosmeo_bg.wasm`, which `init()` fetches and compiles while it downloads (`WebAssembly.instantiateStreaming`), and the fallback is a chunk of its own that a page running WebAssembly never fetches. This skips decoding about 1 MB of base64 before the first step, which matters most in a Worker. Vite and webpack 5 copy the file; with esbuild (`--splitting --format=esm`), copy `kosmeo_bg.wasm` from `node_modules/kosmeo/asset/` beside the bundle. `kosmeo/asset` names the asset form without the fallback. A server that sends the file without the `application/wasm` MIME type still works, through a slower fallback. In Node, pass the bytes: `await init({ module_or_path: readFileSync(...) })`.

Each engine also has an entry of its own, so a page loads only the engine it draws. Each comes in the same forms as `kosmeo` (`kosmeo/energy`, `kosmeo/energy/wasm`, `kosmeo/energy/asset`, `kosmeo/energy/js`) with the same API:

| Entry | Draws | Module, gzipped |
| --- | --- | --- |
| `kosmeo` | every preset | 491 KB |
| `kosmeo/energy` | `kosmeo`, `springs`, `stress`, `focus`, `grouped`, and `classic` and `multilevel`, which `springs` switches to from the lower of `exactBelow` (1,000 unless set) and 5,000 nodes; with `detail: "fast"`, `stress` does too, and `kosmeo` above 300 nodes | 409 KB |
| `kosmeo/force` | `classic`, `multilevel` | 240 KB |
| `kosmeo/layered` | `layered`, `tree`, `radial`, `balloon`, `circle` | 226 KB |

The 3D names follow their 2D preset. A preset of another engine throws a `KosmeoError` with code `EngineNotEnabled` whose message names the entry to import, and `presetNames()` lists only the entry's presets. `entryOf(name)` from `kosmeo/entries` (plain JavaScript, no module) gives `"energy"`, `"force"` or `"layered"` for a preset or 3D name, for code that imports an entry per layout.

graphology graphs lay out directly: `fromGraphology(graph)` from `kosmeo/graphology` gives the node count, edges and attribute arrays a run takes, and `assignPositions(graph, ids, positions)` writes the result back as `x` and `y` (see the [API](api.md#graphology)).

Cytoscape.js lays out with `cytoscape.use(kosmeo)` from `kosmeo/cytoscape`, then `cy.layout({ name: "kosmeo", preset })` (see the [API](api.md#cytoscapejs)). React Flow lays out with `layoutReactFlow(nodes, edges, { preset })` from `kosmeo/reactflow`, which returns the nodes with their positions set (see the [API](api.md#react-flow)).

## Python

```bash
uv add kosmeo
```

```python
import kosmeo

result = kosmeo.layout(3, [[0, 1], [1, 2]], preset="kosmeo")
```

An edge is any pair: a tuple, a list (as JSON loads it) or a numpy row, and the same holds for `captions` and a `start` of points.

networkx and igraph graphs lay out directly: `kosmeo.networkx.layout(G)` returns a networkx `pos` dict and `kosmeo.igraph.layout(g)` an `igraph.Layout`. Install the adapters with `kosmeo[networkx]` or `kosmeo[igraph]`.

## Errors

Bad input is refused when the layout starts, with the index and lengths involved: an edge naming a missing node (`LayoutError::EdgeOutOfRange`), an array of the wrong length (`LayoutError::LengthMismatch`), an option outside its range (`LayoutError::OptionOutOfRange`), a preset whose engine is compiled out (`LayoutError::EngineNotEnabled`), a layout not built yet (`LayoutError::NotImplemented`) and graphs too large for the preset's engine (`LayoutError::TooLarge`: `springs` with `detail: "full"` from the lower of `exactBelow` and 5,000, the energy engine's annealed presets past 20,000, `stress`, `focus` and `grouped` past 1,000,000). Once a layout starts, stepping it and reading its result don't fail.

Each error has a stable code, the variant's name (`error.code()` in Rust). In JavaScript the `Layout` constructor throws a `KosmeoError` with `code` and `detail`:

```js
import init, { isKosmeoError, Layout } from "kosmeo";

await init(); // the classes are bound once init() resolves
try {
  new Layout(nodeCount, edges, options);
} catch (e) {
  if (isKosmeoError(e) && e.code === "TooLarge") console.log(e.detail.limit, e.detail.nodeCount);
}
```

In Python the exception keeps its type (`ValueError` or `NotImplementedError`) and carries `code` and `detail` (a dict with snake_case keys). An option of the wrong shape or type has the code `InvalidOption`.

## Progress

`run.progress().fraction` in JavaScript climbs from 0 to exactly 1 when `step` returns `true`; in Python, pass `on_progress=fn` and `fn(fraction)` is called after every batch of steps:

```python
result = kosmeo.layout(3, [[0, 1], [1, 2]], on_progress=lambda f: print(f"{f:.0%}"))
```

## Work budget

`budget` caps a layout's work in units that are the same on every machine, so a run takes the same steps everywhere and never reads a clock. `"auto"` (the default) lets a force layout of 9,001 nodes at 4 edges per node run as it did without a budget and stops larger graphs at that work; a number caps it lower or higher. The result says what was spent:

```js
options.budget = 20_000_000; // or "auto"
const run = new Layout(nodeCount, edges, options);
while (!run.step(1000)) {}
const { units, planned, auto, cut } = run.result().chosen.budget;
```

```python
out = kosmeo.layout(node_count, edges, "classic", budget=20_000_000)
out["chosen"]["budget"]  # {"units": ..., "planned": ..., "auto": False, "cut": True}
```

A unit is one force evaluation on `classic` and `multilevel`, one annealing move on the energy presets, one moved pair on `stress`. Under `"auto"` the energy presets also have a cap on the counted work of their moves, so every run ends; a run it cuts says so in `cut`. The layouts placed at once (`tree`, `layered`, `radial`, `balloon`, `circle`) take `"auto"` and refuse a number. See [the API](api.md#work-budget) for how the work is planned.
