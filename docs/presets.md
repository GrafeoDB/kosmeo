# Presets & engines

A layout with no preset named uses `kosmeo`. Every preset is a name you pass in the options; options you set override the preset's own values.

## Force-directed and energy presets

| Preset | What it does |
| --- | --- |
| `kosmeo` | The default energy layout: weighted terms for crossings, clearances, angles, siblings, centre and shape |
| `classic` | Parameters similar to ForceAtlas2 |
| `tight` | Energy preset tuned for tight drawings |
| `spectral` | Short edges; lays out on its own from a spectral start |
| `compact` | Energy preset tuned for compact drawings |
| `smooth` | Energy preset tuned for smooth drawings |
| `stress` | Similar to Graphviz neato |
| `multilevel` | Similar to Graphviz sfdp: coarsening by matching with Barnes-Hut forces |

## Structured layouts

| Layout | What it does |
| --- | --- |
| `layered` | Edges flowing one way in layers, as Graphviz dot draws them |
| `tree` | A tree from a root, each depth a row; compact by default, `treeStyle: "tidy"` for the tidy tree |
| `radial` | The same depths as rings around the root |
| `balloon` | Each subtree on a small circle around its parent |
| `circle` | Every node on one circle, ordered for few crossings |
| `focus` | A focus node in the middle (Rust and Python `main_node`, WASM `mainNode`; else the top node by PageRank), every other node on a ring by its hops (`focusRings: "hops"`, the default) or its rank by `"degree"` or `"pagerank"` |
| `grouped` | The nodes of one group in a region of their own: groups from `group`, else `nodeType`, else communities found by Louvain; `groupBounds` in the result holds a box per group |

`tree`, `radial` and `balloon` lay out a spanning tree of each component, so any graph works.

`focus` and `grouped` run on the energy engine, in 2D, below 1,000 nodes. They count every crossing exactly, so they're slow from a few hundred nodes (a 300-node graph takes one to five minutes natively); from 1,000 nodes up they return `LayoutError::TooLarge` instead of handing the graph to `classic`, which would draw neither rings nor groups. The result's `chosen` reports the focus node and the number of rings, or the group source and the number of groups.

`springs` is named but not built yet: it returns `LayoutError::NotImplemented`.

## 3D

`classic` and `multilevel` lay out in 3D with `dimensions: 3`. The other built presets and layouts (`focus` and `grouped` among them) return `LayoutError::Unsupported` for 3D for now, and `springs` `LayoutError::NotImplemented` in any dimension. Layouts with a 3D form of their own also answer to a 3D name, an alias for the preset with `dimensions: 3`: `orbit` (`focus`), `stack` (`layered`), `cone` (`tree`), `onion` (`radial`), `bubble` (`balloon`), `islands` (`grouped`) and `ball` (`circle`). The names are accepted today; the 3D layouts behind them aren't built yet.

## Sizes

The energy presets (`kosmeo`, `tight`, `spectral`, `compact`, `smooth`, `stress`) lay out in exact mode below `exact_below` nodes (1,000 by default); from there up the graph goes to the force engine with `classic`'s forces, so a `spectral` layout of 5,000 nodes is a `classic` one. The routed result says so in `drawn_reason`. `detail: "full"` keeps the energy engine at any size, up to the 20,000-node limit.

Inside the energy engine `exact_below` also ends the exact mode: from there up stress compares each node's edges plus 50 pivots instead of every pair, and the presets start from Pivot MDS (a `start: "planar"` the caller chose stays planar). Raising `exact_below` above 1,000 keeps larger graphs on the energy engine in exact mode, with a hop table of 2 n² bytes (18 MB at 3,000 nodes).

## Engines

Three engines sit behind the presets, each a Cargo feature:

- **Energy** (`kosmeo-energy`): annealing over the weighted terms; every stress pair below `exact_below` nodes (1,000 by default), edges plus 50 pivots from there up.
- **Multilevel force** (`kosmeo-multilevel`): coarsening by matching, Barnes-Hut forces, in 2D and 3D; finishes 1,000 to 9,001-node graphs in 0.2 to 1.8 s natively.
- **Layered** (`kosmeo-layered`): cycle removal, layer assignment (network simplex up to 1,000 nodes, longest path above), crossing reduction by median and transposition sweeps, and dot-style coordinates (Brandes and Köpf above 4,000 nodes plus edges); also the tree layouts and the circle order.

## Determinism

The same input and seed give the same positions on every platform: native, WASM and Python produce byte-identical layouts, and CI compares native against WASM.
