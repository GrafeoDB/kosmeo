# Recipes

kosmeo has 12 standard layouts, its presets. A recipe is a preset plus a few options, kept as a JSON file to copy or load: one per standard layout with its main dials spelled out to tune from, and a few more for looks that used to be presets of their own. Recipes are not loaded by name from the packages; pass their options in as below.

Each file holds `name`, `about` (when to use it), `preset` (the standard it starts from), `options`, optionally `graphs` (the test graphs it's checked on), and `measured`: the crossings, overlaps, nodes on edges and hash it gave on each of them, written by the check. Option names are the JavaScript ones; Python takes the same options in snake case (`treeStyle` is `tree_style`), and dial names (`cross_angle`) are the same everywhere.

JavaScript:

```js
import init, { Options, runLayout } from "kosmeo";

await init();
const recipe = await (await fetch("recipes/compact.json")).json();
const options = Object.assign(new Options(), { preset: recipe.preset, ...recipe.options });
const result = await runLayout(nodeCount, edges, options);
```

Python:

```python
import json, re, kosmeo

recipe = json.load(open("recipes/compact.json"))
options = {re.sub(r"(?<!^)(?=[A-Z])", "_", k).lower(): v for k, v in recipe["options"].items()}
result = kosmeo.layout(node_count, edges, recipe["preset"], **options)
```

Rust, the same options as fields:

```rust
use kosmeo::{LayoutOptions, Preset, Start, Term};

let options = LayoutOptions {
    dials: vec![(Term::Cross, 0.199), (Term::CrossAngle, 0.3495), (Term::Centre, 0.0)],
    compactness: Some(0.67),
    start: Start::Planar,
    ..LayoutOptions::preset(Preset::Kosmeo)
};
```

A recipe that sets `start` keeps that start at every size; from 1,000 nodes up the presets' own start gives way to the faster pivot start, and a recipe's doesn't.

<!-- recipes table: written by the recipes check, do not edit -->

| Recipe | Starts from | When to use it |
| --- | --- | --- |
| [classic](classic.json) | `classic` | The classic force-directed look; fast at any size, and the one that takes a warm start for live updates. |
| [kosmeo](kosmeo.json) | `kosmeo` | The default: few crossings, clear nodes and labels, even edges. Start here and tune the dials. |
| [stress](stress.json) | `stress` | Drawn distances follow hop distances, and nothing else; the plainest map of a graph's shape. |
| [multilevel](multilevel.json) | `multilevel` | Spring-electrical forces on a coarsened hierarchy, for large graphs. |
| [springs](springs.json) | `springs` | Spring-electrical: every pair repels and edges pull short, from a spectral start. |
| [focus](focus.json) | `focus` | One node in the middle, every other node on a ring by its hops, degree or PageRank. |
| [layered](layered.json) | `layered` | Edges flowing one way in layers, for DAGs, pipelines and call graphs. |
| [tree](tree.json) | `tree` | A tree from a root, each depth a row. |
| [radial](radial.json) | `radial` | A tree's depths as rings around the root. |
| [balloon](balloon.json) | `balloon` | Each subtree on a small circle around its parent. |
| [grouped](grouped.json) | `grouped` | Each group in a region of its own: groups from `group`, else node types, else communities. |
| [circle](circle.json) | `circle` | Every node on one circle, ordered for few crossings. |
| [compact](compact.json) | `kosmeo` | A tighter drawing with crossings weighed less; for small graphs in a small space. Close to the former `compact` preset, not identical. |
| [smooth](smooth.json) | `kosmeo` | Even angles and sibling spacing over few crossings, for a calm look. Close to the former `smooth` preset, not identical. |
| [spectral](spectral.json) | `kosmeo` | Short edges from a spectral start: an even, open drawing of meshes and sparse graphs. |
| [tree-compact](tree-compact.json) | `tree` | The compact tree, which is `tree` itself: each node aligned with a median neighbour, rows packed narrow. |
| [tree-tidy](tree-tidy.json) | `tree` | The tidy tree: parents centred over their children, mirrored subtrees drawn mirrored. |

<!-- end of the recipes table -->

Every recipe is checked with each release, and in every pull request: see [adding a recipe](../CONTRIBUTING.md#adding-a-recipe).
