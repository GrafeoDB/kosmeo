<picture>
  <source media="(max-width: 556px) and (prefers-color-scheme: dark), (min-width: 768px) and (max-width: 844px) and (prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/.github/readme/header-narrow-dark.svg">
  <source media="(max-width: 556px), (min-width: 768px) and (max-width: 844px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/.github/readme/header-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/.github/readme/header-dark.svg">
  <img alt="Kosmeo: Graph layout for node-link views, in Rust, WebAssembly and Python." src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/.github/readme/header-light.svg" width="100%">
</picture>

[![CI](https://github.com/GrafeoDB/kosmeo/actions/workflows/ci.yml/badge.svg?branch=main&event=push)](https://github.com/GrafeoDB/kosmeo/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush)
[![docs](https://github.com/GrafeoDB/kosmeo/actions/workflows/pages.yml/badge.svg?branch=main)](https://kosmeo.dev/)
[![Crates.io](https://img.shields.io/crates/v/kosmeo.svg)](https://crates.io/crates/kosmeo)
[![PyPI](https://img.shields.io/pypi/v/kosmeo.svg)](https://pypi.org/project/kosmeo/)
[![npm](https://img.shields.io/npm/v/kosmeo.svg)](https://www.npmjs.com/package/kosmeo)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

kosmeo is fast, fully customisable, force-directed graph layout for the web, in 2D, 2.5D and 3D. One call takes the graph as flat arrays, a named preset and any options that override it, and returns positions in 2D or 3D. The same engine runs in Rust, in the browser (WebAssembly, or plain JavaScript where WebAssembly is refused) and in Python, and gives the same positions in each. Documentation: [kosmeo.dev](https://kosmeo.dev).

Every layout below is a preset: a named set of predefined options on that same call, not a separate API. Start from the closest one and override any of its options to tune the exact look.

## Install

```bash
cargo add kosmeo          # Rust
npm install kosmeo        # browser and Node, WebAssembly
uv add kosmeo             # Python
```

On JSR (`@kosmeo/kosmeo`) the engine comes without its plain-JavaScript fallback; a page whose Content Security Policy refuses WebAssembly uses `npm:kosmeo`.

## Example

Rust:

```rust
use kosmeo::{GraphInput, LayoutOptions, Preset};

let graph = GraphInput::new(3, vec![[0, 1], [1, 2]]);
let result = kosmeo::layout(&graph, &LayoutOptions::preset(Preset::Kosmeo))?;
let [x, y] = [result.positions[0], result.positions[1]];
```

JavaScript: `runLayout` lays out in slices without blocking the page, with a frame to draw while it runs:

```js
import init, { Options, runLayout } from "kosmeo";

await init();
const options = new Options();
options.preset = "classic";
const result = await runLayout(3, new Uint32Array([0, 1, 1, 2]), options, {
  onFrame: ({ positions }) => draw(positions),
});
draw(result.positions);
result.free();
options.free();
```

A graphology graph goes in and gets its positions back through `kosmeo/graphology`:

```js
import { fromGraphology, assignPositions } from "kosmeo/graphology";

const { ids, nodeCount, edges } = fromGraphology(graph);
const result = await runLayout(nodeCount, edges, options);
assignPositions(graph, ids, result.positions); // x and y on every node
result.free();
```

Python:

```python
import kosmeo

result = kosmeo.layout(3, [[0, 1], [1, 2]], preset="kosmeo")
```

Positions are `x, y` pairs (`x, y, z` in 3D) in layout units, with y pointing up as in sigma.js; on a canvas or in SVG, where y points down, draw node `i` at `(x, -y)`.

## Gallery

Each tile is a preset with its default options, on a graph it suits, drawn by kosmeo from `scripts/gallery.ts`. They are starting points: the same call with other options set gives a different look ([options](https://kosmeo.dev/api/#options-worth-knowing)).

<table>
<tr>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/kosmeo-dark.svg"><img alt="kosmeo: the home sample, 34 nodes" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/kosmeo-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#force-directed-and-energy-presets"><code>kosmeo</code></a>: the home sample, 34 nodes</td>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/classic-dark.svg"><img alt="classic: the home sample" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/classic-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#force-directed-and-energy-presets"><code>classic</code></a>: the home sample</td>
</tr>
<tr>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/stress-dark.svg"><img alt="stress: the home sample" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/stress-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#force-directed-and-energy-presets"><code>stress</code></a>: the home sample</td>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/springs-dark.svg"><img alt="springs: the home sample" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/springs-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#force-directed-and-energy-presets"><code>springs</code></a>: the home sample</td>
</tr>
<tr>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/multilevel-dark.svg"><img alt="multilevel: a clustered graph, 1,000 nodes" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/multilevel-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#force-directed-and-energy-presets"><code>multilevel</code></a>: a clustered graph, 1,000 nodes</td>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/layered-dark.svg"><img alt="layered: the home sample" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/layered-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#structured-layouts"><code>layered</code></a>: the home sample</td>
</tr>
<tr>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/tree-dark.svg"><img alt="tree: grafeo's folder tree, 380 nodes" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/tree-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#structured-layouts"><code>tree</code></a>: grafeo's folder tree, 380 nodes</td>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/radial-dark.svg"><img alt="radial: grafeo's folder tree" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/radial-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#structured-layouts"><code>radial</code></a>: grafeo's folder tree</td>
</tr>
<tr>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/balloon-dark.svg"><img alt="balloon: grafeo's folder tree" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/balloon-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#structured-layouts"><code>balloon</code></a>: grafeo's folder tree</td>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/circle-dark.svg"><img alt="circle: the home sample" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/circle-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#structured-layouts"><code>circle</code></a>: the home sample</td>
</tr>
<tr>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/focus-dark.svg"><img alt="focus: the home sample, around Richard" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/focus-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#structured-layouts"><code>focus</code></a>: the home sample, around Richard</td>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/grouped-dark.svg"><img alt="grouped: the home sample, a region per type" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/grouped-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#structured-layouts"><code>grouped</code></a>: the home sample, a region per type</td>
</tr>
<tr>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/hide-dark.svg"><img alt="hide: one type on a lower layer (2.5D)" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/hide-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/api/#options-worth-knowing"><code>hide</code></a>: one type on a lower layer (2.5D)</td>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/kosmeo-folders-dark.svg"><img alt="kosmeo: grafeo's folder tree, no crossings" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/kosmeo-folders-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#force-directed-and-energy-presets"><code>kosmeo</code></a>: grafeo's folder tree, no crossings</td>
</tr>
</table>

In 3D, the same call with `dimensions: 3`, each tile seen from one fixed oblique view, nearer nodes brighter: `kosmeo` anneals the same energy in space, and seven layouts have a 3D form of their own ([3D](https://kosmeo.dev/presets/#3d)).

<table>
<tr>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/kosmeo-3d-dark.svg"><img alt="kosmeo in 3D: the home sample, the same energy in space" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/kosmeo-3d-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#3d"><code>kosmeo</code></a> in 3D: the home sample, the same energy in space</td>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/classic-3d-dark.svg"><img alt="classic in 3D: the clustered graph" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/classic-3d-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#3d"><code>classic</code></a> in 3D: the clustered graph</td>
</tr>
<tr>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/ball-dark.svg"><img alt="ball (circle in 3D): the home sample" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/ball-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#3d"><code>ball</code></a> (<code>circle</code> in 3D): the home sample</td>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/cone-dark.svg"><img alt="cone (tree in 3D): grafeo's folder tree" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/cone-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#3d"><code>cone</code></a> (<code>tree</code> in 3D): grafeo's folder tree</td>
</tr>
<tr>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/stack-dark.svg"><img alt="stack (layered in 3D): grafeo's folder tree" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/stack-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#3d"><code>stack</code></a> (<code>layered</code> in 3D): grafeo's folder tree</td>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/onion-dark.svg"><img alt="onion (radial in 3D): grafeo's folder tree" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/onion-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#3d"><code>onion</code></a> (<code>radial</code> in 3D): grafeo's folder tree</td>
</tr>
<tr>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/bubble-dark.svg"><img alt="bubble (balloon in 3D): grafeo's folder tree" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/bubble-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#3d"><code>bubble</code></a> (<code>balloon</code> in 3D): grafeo's folder tree</td>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/orbit-dark.svg"><img alt="orbit (focus in 3D): the home sample, around Richard" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/orbit-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#3d"><code>orbit</code></a> (<code>focus</code> in 3D): the home sample, around Richard</td>
</tr>
<tr>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/islands-dark.svg"><img alt="islands (grouped in 3D): the clustered graph, a ball per type" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/islands-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#3d"><code>islands</code></a> (<code>grouped</code> in 3D): the clustered graph, a ball per type</td>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/hide-3d-dark.svg"><img alt="kosmeo in 3D with hide: the hidden type one band behind" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/hide-3d-light.svg" width="100%"></picture><br><a href="https://kosmeo.dev/presets/#3d"><code>kosmeo</code></a> in 3D with <code>hide</code>: the hidden type one band behind</td>
</tr>
</table>

## Features

- **Presets:** 12 standard layouts. Force-directed and energy: `kosmeo`, `classic` (the classic force-directed look), `stress` (drawn distances follow hop distances), `springs` (spring forces from a spectral start) and `multilevel` (spring-electrical forces on a coarsened hierarchy).
- **Recipes:** a preset plus a few options, as JSON files to copy or load, checked with every release: one per standard layout, and looks such as `spectral`, `compact`, `smooth` and the tidy tree. See [recipes](recipes/README.md).
- **Structured layouts:** `layered`, `tree`, `radial`, `balloon` and `circle`; `focus` (rings around a focus node) and `grouped` (a region per group), annealed below 1,000 nodes (slow above a few hundred) and built from 1,000 up to 20,000.
- **Sizes:** `kosmeo` and `stress` stay on the energy engine at every size, up to 20,000 nodes (exact mode below 1,000, edge and pivot pairs from there); from 50 nodes `kosmeo` starts from `classic`'s result and removes crossings from it. `springs` goes to the force engine with `classic`'s forces from 1,000 nodes, and `detail: "fast"` sends `kosmeo` and `stress` there too. From a few thousand nodes their energy runs take long (`stress` longest): set a numeric `budget` (2D only), pass `stop` to `runLayout`, or use `detail: "fast"`.
- **Runs without blocking:** `runLayout` steps a layout in slices on the main thread, in a Worker or in Node, with frames, abort and resume, and gives the same result bytes as a direct run.
- **A work budget:** `budget` ("auto", or a number of work units: force evaluations on the force presets, annealing moves on the energy ones) bounds the work the same way on every machine; large force layouts stop at it, coarse levels first.
- **Adding nodes:** `place: "new"` adds nodes to a drawn layout without moving the others; each new node lands within 2 edge lengths of its anchor.
- **Live drag:** `drag(node, x, y)` holds a node at the pointer while `classic` runs, and after it is done relaxes only the nodes up to 3 hops away; `release` keeps the pin or frees it.
- **Modes:** 2D; 3D, with `kosmeo`, `stress`, `springs`, `classic` and `multilevel` in space and seven 3D forms (`ball`, `orbit`, `stack`, `cone`, `onion`, `bubble`, `islands`); a node or edge type hidden on a lower layer (2.5D, and in 3D one band behind).
- **Three engines:** energy (weighted terms: crossings, clearances, angles, siblings, centre, shape), multilevel force (Barnes-Hut) and layered; each a Cargo feature.
- **Deterministic:** the same input and seed give the same positions, in every binding.
- **Tunable to the constant:** `tuning` sets any of 32 engine constants (clearances, the anneal schedule, coarsening, the measures' gaps) and `restarts` keeps the best of several energy runs; unset, both leave the layout as it was.
- **Steppable:** `step(n)` for animated layouts, and `finish()` to end a run early with a clean result on the caller's own time limit; no engine reads a clock.
- **Loading:** `kosmeo` and `kosmeo/wasm` inline the module, so a bundler has nothing to resolve; `kosmeo/asset` ships it as a file, compiled while it downloads; `kosmeo/js` is the plain-JavaScript build for pages that refuse WebAssembly. `kosmeo/energy`, `kosmeo/force` and `kosmeo/layered` are entries per engine (`kosmeo/energy` also holds the force engine, for `classic` and `multilevel`), in the same forms: 318, 203 and 246 KB gzipped, against 410 KB for every engine.

> Note: above 500 nodes the default can take a while; use `classic` for speed.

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
