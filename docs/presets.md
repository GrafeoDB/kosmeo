# Presets & engines

Every layout here is a preset: a named set of predefined options on the same API, not a separate algorithm with its own interface. Pass the name in the options, then set any other option on top to tune it; options you set override the preset's own values. A layout with no preset named uses `kosmeo`.

There are 12: `kosmeo`, `classic`, `multilevel`, `springs`, `stress`, `focus`, `grouped`, `layered`, `tree`, `radial`, `balloon` and `circle`. More looks are [recipes](https://github.com/GrafeoDB/kosmeo/tree/main/recipes): a preset plus a few options, in a JSON file to copy or load, checked with every release. The former presets `spectral`, `compact` and `smooth` are recipes now, and so are the two tree styles.

## Force-directed and energy presets

| Preset | What it does |
| --- | --- |
| `kosmeo` | The default energy layout: weighted terms for crossings, clearances, angles, siblings, centre and shape |
| `classic` | The classic force-directed look |
| `stress` | Stress only: drawn distances follow hop distances, or the shortest paths over `edgeLengths` |
| `springs` | Spring-electrical: every pair repels and edges pull short, from a spectral start |
| `multilevel` | Spring-electrical forces on a coarsened hierarchy: coarsening by matching with Barnes-Hut forces |

## Structured layouts

| Layout | What it does |
| --- | --- |
| `layered` | Edges flowing one way in layers |
| `tree` | A tree from a root, each depth a row; compact by default, `treeStyle: "tidy"` for the tidy tree (the `tree-tidy` recipe) |
| `radial` | The same depths as rings around the root |
| `balloon` | Each subtree on a small circle around its parent |
| `circle` | Every node on one circle, ordered for few crossings |
| `focus` | A focus node in the middle (Rust and Python `main_node`, WASM `mainNode`; else the top node by PageRank), every other node on a ring by its hops (`focusRings: "hops"`, the default) or its rank by `"degree"` or `"pagerank"` |
| `grouped` | The nodes of one group in a region of their own: groups from `group`, else `nodeType`, else communities found by Louvain; `groupBounds` in the result holds a box per group |

`tree`, `radial` and `balloon` lay out a spanning tree of each component, so any graph works.

`focus` and `grouped` anneal on the energy engine below 1,000 nodes. They count every crossing exactly, so they're slow from a few hundred nodes (a 300-node graph at 3 edges per node takes about half a minute natively on `grouped`, and 8 s on `focus`, which [makes fewer moves](api.md#work-budget)), up to the [cap on their work](api.md#work-budget), which near 1,000 nodes takes a few minutes. Under `detail: "auto"` (the default) and `"fast"`, from 1,000 to 1,000,000 nodes they are built as their 3D forms are, in the plane, and `drawnReason` says so; `detail: "full"` keeps them annealed, up to 20,000 nodes and the same cap. Built: `focus` puts each node on its ring near the mean angle of its neighbours, with nodes on a ring at least the widest node's width (its caption included) plus a 0.5 `edgeLength` gap apart; `grouped` lays each group out with `classic` and places the groups apart by how they link, at least one edge length between them. Built this way they're fast, with several times `classic`'s crossings and fewer overlaps. `focus` leaves no overlaps; `grouped` inherits `classic`'s overlaps inside large groups. They refuse `frame` and `start`, as the 3D forms do, and report term weights and dials as ignored in `chosen.goals`. The result's `chosen` reports the focus node and the number of rings, or the group source and the number of groups.

`springs` repels every pair at every size, so with `detail: "full"` it returns `LayoutError::TooLarge` from `exact_below` nodes up (at most 5,000). Its runs end at the [cap on their work](api.md#work-budget), which cuts them from about 800 nodes at 3 edges per node; a numeric `budget` runs longer, and from 50 to 999 nodes `detail: "full"` plans twice the moves.

## 3D

`classic`, `multilevel`, `kosmeo`, `stress`, `springs` and the 3D forms lay out in 3D. Each form takes its 2D preset with `dimensions: 3`, or its 3D name:

| 3D name | 2D preset | What it does |
| --- | --- | --- |
| `ball` | `circle` | Every node on one sphere, along a spiral in the circle's ring order |
| `cone` | `tree` | Each depth one edge length below the last, its nodes on a ring around the root's axis, spaced as `radial` spaces its rings |
| `stack` | `layered` | Each layer on a plane one edge length below the last, its order folded into a square grid |
| `onion` | `radial` | Each depth on a sphere around the root, each subtree in a patch of its parent's |
| `bubble` | `balloon` | Each node's children on a sphere around it, facing away from its parent |
| `orbit` | `focus` | The focus node at the centre, every other node on a shell by hops, degree or PageRank (`focusRings`) |
| `islands` | `grouped` | Each group in a ball of its own, the balls placed by how the groups link; `groupBounds` holds 6 floats per group |

`kosmeo`, `stress` and `springs` lay out in 3D with their own energy: the same terms, weights and method as in 2D with a third coordinate, so each keeps its character and takes a shape of its own, unrelated to its 2D drawing. Edges don't cross in space, so node-edge and edge-edge clearance, measured in space, carry the goal against clutter. The 3D counterpart of shape is a ball term: each node past the radius of the ball the layout fills pays the square of how far past, so the outline stays round instead of spreading into a slab; it has the same weight on all three, and the `shape` dial or raw weight sets it. Angles, captions and the crossing terms have no 3D form. The area becomes the volume of a ball. `kosmeo` starts by the graph's size as in 2D (`chosen.start`): below 50 nodes from 3D Pivot MDS, from 50 from `classic`'s 3D result; `stress` and `springs` start from 3D Pivot MDS. On random graphs of 100 and 1,000 nodes, `kosmeo` 3D leaves 0 and 50 nodes on edges and 11 and 2,481 close edge pairs, where `classic` 3D leaves 36 and 654 and 122 and 3,871, without overlaps; it takes 0.95 s at 100 nodes, 11.6 s at 500 and 34 s at 1,000, about twice its 2D run.

In 3D, `edgeLength` is the edge length and `size` the sphere radius. `classic`'s `gravity` defaults to 0.2 in 3D (0.05 in 2D) so it holds a round form; at 0.05 it lies flat on small or sparse graphs (karate's smallest principal spread a quarter of its largest, 0.48 at 0.2). `kosmeo`'s coarse path refines at 0.04 in 3D (0.01 in 2D). An explicit `gravity` wins. Captions are ignored. `orbit` and `islands` run up to 1,000,000 nodes, as `focus` and `grouped` in 2D do. The forms refuse `frame`, `previous`, `pinned`, `anchor` and `place: "new"` (`LayoutError::Unsupported`, naming the 3D form), and so do `kosmeo`, `stress` and `springs` in 3D, which also refuse a `start` other than the preset's own; `stress` takes `previous` with `pinned` there with its own term weights, as in 2D. `hide` works in 3D on the presets that take it in 2D (`kosmeo`, `classic`, `multilevel`, `stress` and `springs`), cold or from an open view (`previous`, three coordinates a node): the graph without the hidden types is laid out in 3D, and `classic` places the hidden nodes on the front view (x and y) as in 2D, one band (2 `edgeLength`) behind the visible part in z, on `layer` -1 at `opacity` 0.25. `hide: "auto"` picks the type 2.5D would.

## Overlaps

A preset can end with nodes on each other: `classic` and `multilevel` from about 2,000 edges or with large nodes (and `springs` and `grouped` where they draw with `classic`'s forces; `kosmeo`'s coarse path clears its own unless `clear_overlaps` is off), `stress` with captions on some graphs, and `layered`, `tree`, `radial`, `balloon` and `circle` with captions or nodes wider than an edge length. `clear_overlaps` (WASM `clearOverlaps`) ends them all, at the cost of room; what it does depends on the preset:

| Presets | What clears the overlaps | What stays | Area on 14 graphs of 249 to 7,920 nodes |
| --- | --- | --- | --- |
| `classic`, `multilevel` and the energy presets | The layout grows until half a pair of boxes per node still meets, then those are pushed apart | Crossings within 2 % (37 more of 884 on one graph), stress within 0.001 or lower | 1 to 6 times with circles, 1 to 15 with captions |
| `layered`, `tree` | The layout grows, across and down apart | Rows, order and crossings | 1.2 to 1.4 times with captions |
| `radial`, `balloon`, `circle` and the 3D forms | The layout grows evenly | Every angle and crossing | 1.1 to 5.9 times with captions; `circle` 10 to 11 |

Growing goes past the size `compactness` asks for, and a drawing whose nodes lie in heaps grows far more: `classic` on 20,000 nodes and 80,000 edges leaves 1.4 million overlaps, and clearing them takes 164 times the area. Nothing grows around pinned nodes or under `place: "new"`: the other nodes are pushed, and one wedged between pinned nodes moves to the nearest free spot. With a `frame`, the energy and force presets push instead of growing, as `pushCap` does without its cap. Where the nodes fit, that clears them: `classic` on 1,000 nodes and 4,000 edges in 1380 by 796 goes from 431 overlaps to 0 with 0.2 % more crossings. Where they don't, it can't: 2,890 nodes in the same frame go from 9,156 to 2,062 with 60 % more crossings.

## Sizes

The energy presets lay out in exact mode below `exact_below` nodes (1,000 by default) and with edge and pivot pairs from there up. Under `detail: "auto"`, `kosmeo` above `tuning.coarseTarget` nodes (300 by default), or above `exact_below` when that is lower, takes the coarse path: the graph is coarsened to about that many nodes (leaves folded into their neighbour, nodes without edges bundled, the rest grouped by label propagation), the energy engine lays out the coarse graph, and `classic`'s forces refine it level by level down to every node. With `gravity` on auto the refinement pulls to the centre at 0.01 in 2D and 0.04 in 3D, a fifth of `classic`'s pull, so the layout keeps the energy engine's types and branches instead of `classic`'s round disc; a `gravity` the caller sets is used as given. In 2D, with a pull below `classic`'s, the refined layout is then untangled: a node whose edges cross others moves towards its neighbours' centre, where they cross fewer, when its box fits there, so each of the 13 sparse example graphs from 300 nodes crosses no more than under `classic`. A graph that won't coarsen that far, or whose coarse graph has more than 3 edges per node, has its coarse graph laid out by `classic`'s forces instead of the energy engine, then refined at the same pull; such a layout is crowded, so in 2D it is untangled after the room growth, on 6 times the result's budget, and each of the 9 such example graphs from 300 nodes crosses no more than under `classic`; `drawn_reason` says so. Under `clearOverlaps` auto the coarse path clears the overlaps it leaves. Options with no place in the coarse path (a given start, `previous`, `pinned`, `restarts` above 1, `frame`, `edgeLengths`) keep the exact engine. `detail: "full"` keeps `kosmeo` on the exact engine at every size. `stress` stays on the energy engine at every size, up to 1,000,000 nodes; with another term's weight set, or with `detail: "full"`, up to the engine's 20,000. `kosmeo` has no limit of its own on the coarse path and 20,000 nodes where it keeps the exact engine; `springs` goes to the force engine with `classic`'s forces from the lower of `exact_below` and 5,000 nodes. `detail: "fast"` routes `stress` there from `exact_below`, and `kosmeo` from `tuning.coarseTarget`, for a quick drawing with more crossings; `detail: "full"` keeps `springs` on the energy engine (see above). A routed result says so in `drawn_reason`. On the energy engine a run grows with the graph, up to its cap: from about 1,000 nodes `kosmeo` with `detail: "full"` takes a minute or more natively. `stress` doesn't anneal (see [engines](#engines)), so it stays quick. A numeric `budget` caps their work lower, `stop` in `runLayout` ends a run early with the result of the work done, and `detail: "fast"` draws with `classic` instead.

`kosmeo`'s own start is `start: "auto"`. On a graph with edges: below 50 nodes the planar start and one annealing phase; from 50 nodes `classic`'s result as the start, refined by the floor phase alone; a forest at any size the planar start and the floor phase, keeping no move that adds a crossing. A graph without edges starts on a spiral and runs the schedule; one node sits at the origin. `chosen.start` (Python `chosen["start"]`) reports `{ name, area, reason }`.

Inside the energy engine `exact_below` also ends the exact mode: from there up stress compares each node's edges plus pivots instead of every pair (50; `stress` without other goals takes 500,000 over the node count below 10,000 nodes), and the presets start from Pivot MDS (a `start: "planar"` the caller chose stays planar). Raising `exact_below` above 1,000 keeps larger graphs in exact mode, up to 5,000 nodes, with a hop table of 2 n² bytes.

## Engines

Three engines sit behind the presets, each a Cargo feature:

- **Energy** (`kosmeo-energy`): annealing over the weighted terms; every stress pair below `exact_below` nodes (1,000 by default), edges plus pivots from there up. `stress` goes over those pairs 30 times by stochastic gradient descent on integer positions instead, moving each pair towards its hop distance (with `edgeLengths`, the length of its shortest path). Past 20,000 nodes it starts from Pivot MDS as it is. Each of the last 5 rounds draws new pivots at random: with the same ones throughout, nodes equally far from each of them end up on top of each other. Hops are counted up to 65,534: nodes farther apart than that count as that far, so the longest paths curl. When the caller gives another term weight (say `cross`), the annealing follows from there with every term.
- **Multilevel force** (`kosmeo-multilevel`): coarsening by matching, Barnes-Hut forces, in 2D and 3D; finishes 1,000 to 9,001-node graphs in 0.2 to 1.8 s natively.
- **Layered** (`kosmeo-layered`): cycle removal, layer assignment (network simplex up to 1,000 nodes, longest path above), crossing reduction by median and transposition sweeps, and dot-style coordinates (Brandes and Köpf above 4,000 nodes plus edges); also the tree layouts and the circle order.

## Determinism

The same input and seed give the same positions on every platform: native, WASM and Python produce byte-identical layouts, and CI compares native against WASM. Since 0.4.0, `classic` in 2D and 3D, `multilevel` in 2D and 3D, and `stress` compute on whole numbers, with positions in steps of a 256th of their unit, so the same sums come out on any hardware and in any order.
