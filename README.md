# kosmeo

Graph layout for node-link views: one call lays out your graph, given as flat arrays, with a named preset and options that override it, in 2D or 3D. Written in Rust, for the browser (WebAssembly), Python and native use.

## Install

```bash
cargo add kosmeo          # Rust
npm install kosmeo        # browser, WebAssembly
uv pip install kosmeo     # Python
```

## Example

```rust
use kosmeo::{GraphInput, LayoutOptions, Preset};

let graph = GraphInput::new(3, vec![[0, 1], [1, 2]]);
let result = kosmeo::layout(&graph, &LayoutOptions::preset(Preset::Spectral))?;
let [x, y] = [result.positions[0], result.positions[1]];
```

In the browser, your worker drives the layout in steps and posts positions:

```js
import init, { Layout, Options } from "kosmeo";
await init();
const options = new Options();
options.preset = "spectral";
const run = new Layout(3, new Uint32Array([0, 1, 1, 2]), options);
while (!run.step(100)) postMessage(run.positions());
```

## Screenshots

The lab's home sample graph (34 nodes, 67 edges) as three presets draw it, nodes coloured by type:

**`kosmeo`**

![kosmeo layout](assets/layout-kosmeo.png)

**`spectral`**

![spectral layout](assets/layout-spectral.png)

**`classic`** (parameters similar to forceatlas2)

![classic layout](assets/layout-classic.png)

## Features

- **Presets:** `kosmeo`, `classic` (parameters similar to ForceAtlas2), `tight`, `spectral` (short edges), `compact`, `smooth`, `stress` (similar to Graphviz neato) and `multilevel` (similar to sfdp).
- **Structured layouts:** `layered` (as Graphviz dot), `tree`, `radial`, `balloon` and `circle`; `focus` (rings around a focus node) and `grouped` (a region per group) in 2D below 1,000 nodes, slow above a few hundred nodes. `springs` is named but not built yet.
- **Sizes:** the energy presets (`kosmeo`, `tight`, `spectral`, `compact`, `smooth`) lay out in exact mode below 1,000 nodes; from 1,000 up the graph goes to the force engine with `classic`'s forces, so a `spectral` layout of 5,000 nodes is a `classic` one.
- **Three engines:** energy (weighted terms: crossings, clearances, angles, siblings, centre, shape), multilevel force (Barnes-Hut) and layered; each a Cargo feature.
- **Modes:** 2D; 3D on `classic` and `multilevel`; a node or edge type hidden on a lower layer (2.5D).
- **Deterministic:** the same input and seed give the same positions.
- **Steppable:** `step(n)` for animated layouts and caller-side time caps; no engine reads a clock.

## Crates

| Crate | Contents |
| --- | --- |
| `kosmeo` | The facade: `layout`, `create_layout`, presets |
| `kosmeo-core` | Input, options, output, graph, shapes, the `Engine` trait |
| `kosmeo-energy` | The energy engine |
| `kosmeo-multilevel` | The multilevel force engine |
| `kosmeo-layered` | The layered engine |
| `crates/bindings/wasm` | `kosmeo` on npm |
| `crates/bindings/python` | `kosmeo` on PyPI |

## License

Apache-2.0
