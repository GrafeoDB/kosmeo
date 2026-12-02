# Quickstart

kosmeo takes a graph as flat arrays — a node count and an edge list of `[from, to]` index pairs — plus a named preset. The same call works in Rust, the browser and Python.

## Rust

```bash
cargo add kosmeo
```

```rust
use kosmeo::{GraphInput, LayoutOptions, Preset};

let graph = GraphInput::new(3, vec![[0, 1], [1, 2]]);
let result = kosmeo::layout(&graph, &LayoutOptions::preset(Preset::Spectral))?;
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
options.preset = "spectral";

const run = new Layout(3, new Uint32Array([0, 1, 1, 2]), options);
while (!run.step(100)) {
  postMessage(run.positions()); // draw progress from your worker
}
```

Pages that refuse WebAssembly still lay out: the `kosmeo` entry falls back to a plain-JavaScript build of the same engine when instantiating the module fails, with byte-identical positions. `backend()` reports `"wasm"` or `"js"`, and `kosmeo/js` imports the JS build directly.

## Python

```bash
uv pip install kosmeo
```

```python
import kosmeo

result = kosmeo.layout(3, [[0, 1], [1, 2]], preset="spectral")
```

networkx and igraph graphs lay out directly — `kosmeo.networkx.layout(G)` returns a networkx `pos` dict and `kosmeo.igraph.layout(g)` an `igraph.Layout`. Install the adapters with `kosmeo[networkx]` or `kosmeo[igraph]`.

## Errors

Bad input is refused with the index and lengths involved — an edge naming a missing node (`LayoutError::EdgeOutOfRange`), an array of the wrong length (`LayoutError::LengthMismatch`), an option outside its range (`LayoutError::OptionOutOfRange`), a preset whose engine is compiled out (`LayoutError::EngineNotEnabled`), a layout not built yet (`LayoutError::NotImplemented`), and graphs over 20,000 nodes (`LayoutError::TooLarge`).
