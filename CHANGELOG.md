# Changelog

All notable changes to kosmeo, graph layout for node-link views.

## [0.4.2] - Unreleased

### Changed

- **`tree` lays out large graphs in a fraction of the time**: a tree of 50,000 nodes takes 3.0 s in WebAssembly instead of 21.1 s, one of 20,000 takes 1.0 s instead of 4.2 s, and one of 1,000 takes 69 ms instead of 207 ms. The exact placement starts from the tidy one, and fewer widths are tried for the rows of subtrees, so some drawings change position once: of the 33 example graphs above 100 nodes 19 do, without any overlap, and with at most 0.3 % more crossings.
- **`focus` and `springs` lay out small graphs faster**: in 2D from 50 to 999 nodes, under `budget: "auto"`, `focus` makes a quarter of its moves and `springs` half, so their drawings there change once. In WebAssembly `polbooks` (105 nodes) takes 2.7 s on `focus` instead of 9.1 s and 4.9 s on `springs` instead of 8.9 s. On six example graphs of 62 to 379 nodes `focus` crosses 3 % fewer to 5 % more edges, and `springs` 1 % fewer to 15 % more. Close to 1,000 nodes `springs` takes as long as before, since the cap on its work ends it there. `detail: "full"` draws the 0.4.1 layout, and smaller graphs keep theirs.
- **The package may take 488 KiB compressed, its `energy` entry 408 KiB**: the all-engines module is 482.2 KiB and `energy` 401.9 KiB, where their limits were 480 and 400 KiB. The limits of the `force` and `layered` entries stay.

### Fixed

- **`stress` keeps small parts near the largest one**: in 2D the other components of a graph now go around the largest in rings, instead of in one long row. On a graph of 1,000 nodes in 174 parts the drawing goes from 8,679 by 2,504 to 7,160 by 7,156 (medians of 8 seeds). In 3D they now go around it in shells, instead of inside it or in a lump beside it. Graphs in one piece, pinned nodes and a `start` of your own keep their positions.
- **A node count past what memory holds is refused**: every layout past 3,000,000 nodes in WebAssembly, and past 100,000,000 in Rust and Python, throws `TooLarge` before it reserves memory, where the lower limits of the energy presets don't apply. `new Layout(100_000_000, edges, options)` with `classic` or `tree` ended in `RuntimeError: unreachable`, and in Python 4,294,967,295 nodes ended the whole process. Rust has the limit as `NODE_LIMIT`.

## [0.4.1] - 2026-12-21

Pins release: `stress` in 2D and 3D and `multilevel` in 2D hold pinned nodes where they were, as `classic` does. `kosmeo` draws new layouts above 300 nodes in 2D and 3D, dense graphs included, which no longer draw as `classic` and carry a new `drawnReason`. An unset `clearOverlaps` in JS and Python is now auto, which clears the overlaps on `kosmeo`'s coarse path and leaves them elsewhere.

### Added

- **Pins hold on `stress` and 2D `multilevel`**: `previous` with `pinned` keeps each pinned node at its previous position to the bit and lays out the other nodes around them, on `stress` in 2D and 3D and on `multilevel` in 2D. `previous` without `pinned` is still refused there with `Unsupported`, and `stress` takes pins only with its own term weights.
- **Node loads every `asset` export**: `kosmeo/asset` and the `energy`, `force` and `layered` ones carry a `node` condition to their WASM entry, which has the module inlined, so tests under Node (jsdom included) lay out with the engine where the asset build fetched its `.wasm` by URL and failed.

### Changed

- **`kosmeo` keeps its own look on large graphs**: above 300 nodes the coarse path's refinement pulls to the centre at 0.01 in 2D and 0.04 in 3D when `gravity` is auto, a fifth of `classic`'s, so the layout keeps the energy engine's types and branches instead of `classic`'s round disc, and in 2D a node whose edges cross others then moves towards its neighbours, where they cross fewer. On a 2,890-node graph that gives 50 crossings and no overlaps (144 and none before) in 2 % more time, and each of the 13 sparse example graphs from 300 nodes crosses no more than under `classic`; `gravity: 0.05` (0.2 in 3D) with `clearOverlaps: false` draws the 0.4.0 layout.
- **Dense graphs keep `kosmeo`'s look**: above 300 nodes a graph whose coarse graph keeps more than 3 edges per node, or that stalls above `tuning.coarseTarget` nodes, is no longer drawn as `classic`: `classic`'s forces lay out its coarse graph, the refinement keeps `kosmeo`'s pull, in 2D the layout is untangled after the room growth on 6 times `resultBudget`, and `drawnReason` says "laid out on a coarse graph by classic's forces". Each of the 9 dense example graphs crosses fewer edges than under `classic` (1 to 20 % fewer on average over seeds 1 to 12) and leaves no overlaps (up to 569 under `classic`), in 0.12 to 0.42 s natively in 2D against `classic`'s 0.03 to 0.16 s.
- **`kosmeo`'s coarse path clears its overlaps**: above 300 nodes with `clearOverlaps` unset, `kosmeo` clears the node overlaps it leaves, as `clearOverlaps: true` does; `clearOverlaps: false` keeps them. A layout without overlaps keeps its bytes, so the 13 sparse example graphs from 300 nodes keep theirs at seeds 1 to 12, and grid2000 at seeds 1 to 3 goes from 128 to 134 overlaps to none.
- **An unset `clearOverlaps` is auto in JS and Python**: the WASM and Python bindings pass an unset `clearOverlaps` (`clear_overlaps=None`) as `Switch::Auto`, not `Off`, so it clears overlaps on `kosmeo`'s coarse path only; `false` is still `Off`.

### Fixed

- **Bad node and caption sizes are refused**: a `size`, or a caption width or height, that is NaN, infinite or negative is refused with `OptionOutOfRange` (option `size` or `caption`) when the layout is created. A NaN size crashed the engine (`PanicException` in Python, `RuntimeError: unreachable` in WASM), and an infinite one gave NaN positions.
- **Python takes 3D `previous` and `start`**: both take one point per node of `dimensions` values, as lists, tuples or numpy rows, so 3D pins on `stress` and 3D warm starts work from Python and a result's `positions` pass back as `previous` as they are. A point of the wrong width raises `ValueError` with code `InvalidOption`, and `frame` takes a list too.
- **The crates and the npm package carry the README**: the six crates on crates.io and `kosmeo` on npm show the project README, where 0.4.0 showed none.
- **`Layering` is exported from `kosmeo`**: `use kosmeo::Layering` compiles, as `LayoutOptions::layering` documents; it failed with E0432 before.

## [0.4.0] - 2026-12-14

GPU release: where the browser has WebGPU, the large levels of `classic`, `multilevel` and `kosmeo` and the descent of `stress` run on it, with the same positions as on the CPU. Every `classic`, `multilevel` and `stress` layout with edges changes position once, in 2D and 3D, and so do `kosmeo` from 50 nodes except on forests, 2D `focus`, every `bubble` and every layout with `hide`; above 300 nodes `kosmeo` takes a coarse path, and `detail: "full"` keeps its exact engine. `hide` is refused on the presets that place by structure, and `hideRelayout` and `hideScoreBudget` are removed.

### Added

- **`kosmeo` takes a coarse path on large graphs**: under `detail: "auto"`, above `tuning.coarseTarget` nodes (300 by default, or `exactBelow` when lower) the graph is coarsened to about that many nodes, the energy engine lays out the coarse graph and `classic`'s forces refine it down to every node. On a 2,890-node graph it takes 1.09 s in the browser instead of 22.9 s, with 186 crossings and no overlaps against `classic`'s 6,358 and 1,001.
- **Force layouts run on the GPU**: with WebGPU, `runLayout` hands the large levels of `classic`, `multilevel` and `kosmeo`'s coarse path to the GPU, in 2D and 3D, with the same positions to the byte; `device` is `"auto"` (default), `"cpu"` or `"gpu"`, and `chosen.device` says where a run went. On an RTX 4090 a warm 2D `classic` or `multilevel` run takes 8 to 28 % less time from 9,000 nodes; `"auto"` leaves a GPU that is no faster alone, and never waits for one to get ready.
- **`stress` runs on the GPU**: from `exactBelow` nodes its descent goes there under the same `device` option, to the same bytes in 2D and 3D. On an RTX 4090 that part takes a fifth to a third of its CPU time from 9,000 nodes, while a whole run up to 20,000 nodes takes about as long as on the CPU.
- **`focus`, `grouped`, `orbit` and `islands` lay out up to 1,000,000 nodes**: the limit was 20,000, and stays for `focus` and `grouped` with `detail: "full"`. Natively a graph of 100,000 nodes and 400,000 edges takes 0.4 s as `focus`, 1 s as `orbit` and 2 to 4 s as `grouped` or `islands`.
- **`stress` lays out up to 1,000,000 nodes**: the limit was 20,000. Natively 100,000 nodes and 400,000 edges take about 3.5 s and 260 MB without the measures; `detail: "full"` and other term weights than the preset's keep the old limit.
- **`kosmeo/gpu`**: `gpuLevels` does the same for a caller that steps a `Layout` itself.
- **Edges take a target length**: `edgeLengths` (Python `edge_lengths`) gives each edge a length relative to the others, on `stress`, `kosmeo` and `springs` in 2D and 3D; the `stress` measure then compares with the shortest paths over them. The other presets refuse it with `Unsupported`, and `kosmeo` keeps its exact engine with lengths, so `stress` is the faster choice on large graphs.
- **`hide` takes several types**: `hide: { node: ["City", "Place"], edge: "KNOWS" }` lays the graph out without all of them and places them underneath in one pass; one name works as before, and `hiddenTypes` (Python `hidden_types`) lists every type hidden.
- **`tuning.coarseTarget`**: the size where the coarse path starts, from 50 to 20,000 (Python `coarse_target`).
- **Overlaps can be cleared on every preset**: `clearOverlaps: true` (Rust and Python `clear_overlaps`) grows the layout and pushes apart the nodes that still meet, in 2D and 3D; on 14 graphs of 249 to 7,920 nodes none is left, with at most 2 % more crossings in nearly every case. It is off by default, and a `frame` too small for its nodes keeps some overlaps.
- **Rows and rings keep their shape when overlaps are cleared**: `layered` and `tree` grow across and down separately, `radial`, `balloon` and `circle` evenly, so no node leaves its row or ring.
- **A numeric `budget` works in 3D and on built `focus` and `grouped`**: it was refused as `Unsupported`. Built `grouped` shares it between its runs; built `focus` is placed at once and spends none.
- **Angular resolution is a measure**: `angularResolution` on a JS result (`angular_resolution` in Rust and Python) says how evenly a 2D layout spreads each node's edges, from 0 to 1.
- **JS results say when a count is an estimate**: `partial` is true when the result budget ran out, so `crossings` is an estimate and `clash` a lower bound, as in Rust and Python.
- **JS results hold the spread of edge lengths**: `spread`, which Rust and Python had, is 0 when all edges are equally long.
- **A loosely attached hidden type lies behind as its own layer**: a hidden part where fewer than half its nodes link to the rest is laid out on its own, fitted into the graph's extent and centred behind it, instead of hanging off one node as a cluster.

### Changed

- **Dense graphs draw as `classic` under `kosmeo`'s coarse path**: a graph whose coarse graph keeps more than 3 edges per node, or that won't coarsen to `tuning.coarseTarget` nodes, is drawn by `classic`, and `drawnReason` says so.
- **`detail: "fast"` draws `kosmeo` as `classic` above `tuning.coarseTarget` nodes**, not from 1,000, so `fast` is never slower than the default.
- **2D `classic` runs on integer math**: every 2D `classic` layout with edges changes position once, as do the layouts that start from it or refine with it (`kosmeo` from 50 nodes except on forests, also with `detail: "full"`, its coarse path, `grouped`, 2.5D); on 20 test graphs, crossings and overlaps stay level with 0.3.x on average and a layout takes 6 % less time in the browser. The work units in `chosen.budget` count slightly different pairs, so a numeric `budget` can end a run at another iteration.
- **2D `multilevel` runs on integer math**: every 2D `multilevel` layout with edges changes position once; on 20 test graphs, a layout takes 18 % less time in the WebAssembly build than with the f64 math it replaces, with crossings and overlaps level with it on average. The tree behind its forces uses a theta of 0.7 (0.6 in 0.3.x), and the work units in `chosen.budget` count slightly different pairs.
- **3D `classic` and `multilevel` run on integer math too**: every 3D layout of theirs with edges changes position once, as do `islands` and `kosmeo` in 3D where it starts from `classic` or draws as it, with crossings, overlaps and stress level with 0.3.x on average over the test graphs. In the WebAssembly build a 3D `classic` layout takes 19 % less time, a 3D `multilevel` one as long as before.
- **`stress` is laid out by gradient descent**: it moves node pairs towards their hop distance on integer positions instead of annealing, so every `stress` layout changes once, in 2D and 3D; over 20 test graphs stress falls by 41 % and crossings by 74 % on average, while a graph of 252 nodes with many leaves and a random one of 20,000 nodes get 20 to 30 % more crossings. A unit of its `budget` is one moved pair, and with another term's weight set the annealing runs after the descent.
- **`stress` keeps long paths and rings open**: the finished layout grows until nine in ten edges clear the nodes at their ends, so clearing overlaps no longer folds it up. A path of 900 nodes is drawn as one line, in 2D and 3D.
- **`stress` draws graphs of 1,000 to 10,000 nodes closer to the exact result**: without other goals it measures from as many times `tuning.pivots` as the graph is smaller than 10,000 nodes, and at every size from `exactBelow` up the last rounds draw new pivots. On nine graphs of 1,000 to 8,000 nodes that gives 22 % fewer crossings and 58 % fewer nodes on edges than the fixed 50 for about half again the time.
- **`classic` centres a given `start` on the origin first**, in 2D and 3D, so the same start gives the same layout wherever it lies.
- **Size switches happen only under `detail: "auto"`**: with `detail: "full"`, `focus` and `grouped` stay annealed above 1,000 nodes instead of being built, up to the cap on their work.
- **The WebAssembly build is compiled for speed**: `kosmeo` runs 30 % and `classic` 8 % faster in the browser, for 53 KB more gzipped; the module with every engine is now 483 KB.
- **Rust and Python lay out on several threads**: at most 8 per process, with the same positions whatever their number. Built `grouped` and `islands` take a third to a sixth of the time, five `restarts` about a third, and `classic` half to four fifths of it from 2,000 nodes.
- **`Engine` requires `Send`** (Rust, breaking for other implementations): it also gains `to_end()`, which runs a layout to its end in one call.
- **`focus` crosses fewer edges from 1,000 nodes**: built rings now place each node near its neighbours, so those layouts change once. On graphs of 1,000 to 20,000 nodes most have 2 to 5 times fewer crossings and a tree 20 times fewer, with no overlaps as before.
- **Annealed `focus` starts near its neighbours**: below 1,000 nodes, and with `detail: "full"`, those layouts change once. Dense and clustered graphs have 7 to 60 % fewer crossings and trees as few as before, while a few small sparse graphs have more (the karate club 45 instead of 38, averaged over 12 seeds).
- **A drag costs less while the layout runs**: at 9,000 nodes a step with a held node takes 1.1 to 1.2 times one without, where it took 1.3 to 2.3 times, with the same result.
- **`result()` is quicker**: with the same output, it takes 30 to 55 % less time in 2D and a tenth to a quarter of it in 3D; a 3D `classic` layout of 4,000 nodes and 16,000 edges is measured in 0.3 s, from 3.0 s.
- **Every energy run ends**: under `budget: "auto"` the runs of `kosmeo`, `springs`, `focus`, `grouped` and annealed `stress` have a cap on counted work, in 2D and 3D, and `chosen.budget.cut` says when it shortened one. `springs` on 999 nodes at 4 edges per node took hours and now takes about a minute and a half natively; dense graphs and `springs` from about 600 nodes change position.
- **`chosen.crossingWork` counts all of a move's work**: the grid entries looked at and the node pairs compared per move on average, where it was the crossing candidates counted before the run.
- **The energy engine sets up in steps**: `new Layout` returns sooner and `step` fills the grids a slice at a time, so a page stays responsive between steps.
- **`tree` is quicker**: the search for subtree rows places only the subtrees it can use, so a few trees with subtree rows change slightly. Natively a binary tree of 1,000 nodes takes 18 ms instead of 105 ms, and a deep one of 2,000 nodes 78 ms instead of 918 ms.
- **2.5D lays out the rest of the graph without the hidden type**: `classic` then places the hidden nodes underneath, keeping every visible node still. On a 2,890-node graph `kosmeo`'s exact engine (`detail: "full"`) takes 11.9 s in 2.5D against 22.9 s in 2D, where 0.3.x took 30.9 s in 2.5D; `classic` and `multilevel` stay under half a second.
- **`hide: "auto"` picks the type that removes the most**: the node or edge type that takes out the most nodes plus edges, by default at most half of either (`mostHiddenNodes`, `mostHiddenEdges`), counted before any layout.
- **Hidden nodes follow a drag**: each keeps its place relative to its visible neighbours, so the hidden layer moves with them.
- **A numeric `budget` is split under `hide`**: the visible part gets its share of the nodes plus edges, the pass underneath the rest.
- **`Hide` has a `Several` variant** (Rust, breaking): `Hide::Several { node, edge }` takes lists of type indices, and `Hide` is no longer `Copy`.
- **`classic` levels no longer stop at their second iteration**: with `clusterSeparation` 1 the runs this touched have 13 % fewer crossings for 54 % more work. Layouts with default options are unchanged by it.

### Removed

- **`hide` on the presets that place by structure**: `grouped`, `radial`, `focus`, `tree`, `balloon`, `layered` and `circle` (and their 3D forms) refuse it with `Unsupported`; `kosmeo`, `classic`, `multilevel`, `stress` and `springs` take it.
- **`hideRelayout` and `hideScoreBudget`**: no relayout competes any more, and `chosen.hide` reports only `{ reason }` (Python: `hide_relayout`, `hide_score_budget`, `chosen["hide"]["relayout"]`).

### Fixed

- **Small graphs end with fewer overlapping nodes, sooner**: `classic`, `multilevel` and `stress` try the largest scale right after the layout's own and give up where even that is too tight, and clearing nodes off edges ends once it goes round in circles. A random graph of 300 nodes and 600 edges ends with no overlapping nodes instead of 266, and at 100 nodes and 200 edges `result()` takes 15 to 40 % of the time.
- **Drawings full of crossings lose their overlaps too**: past six crossings per edge only the nodes are moved apart and nodes may stay on edges, where clearing both used to run out of `resultBudget` with neither done.
- **Long paths no longer freeze `result()`**: with nodes 65,535 or more edges apart the measures never ended and ran out of memory; their distances now stop at 65,534.
- **Crossings of very large graphs no longer read 0**: where the result budget ran out on the first edge, the count is now an estimate from that edge, and `partial` is true.
- **Far-off nodes no longer leave overlaps on large graphs**: pulling them in could spend the whole `resultBudget` of an energy preset, so no overlap was cleared; it gets at most half.
- **`bubble` gives binary trees depth**: each level of the tree turns by the golden angle, where a tree with two children per node lay in one plane. Every `bubble` layout changes position; edge lengths stay.
- **Frames no longer jump on graphs of separate parts**: the level below one without edges starts at that level's scale, where a frame could be up to 25,000 edge lengths too large. Results are unchanged.
- **Captions stay apart in a frame without edges**: nodes and captions are pushed apart as drawn where the frame has room; `project: false` or a `pushCap` of 0 switches it off.
- **The spectral start has one orientation**: near-equal largest components count as tied and the first sets the sign, so symmetric graphs such as grids no longer mirror on rounding.

## [0.3.0] - 2026-12-08

Kit release: kosmeo ships kosmeo-view, React views of its layouts, as a second package on npm and JSR with its own changelog ([view/CHANGELOG.md](view/CHANGELOG.md)). The Rust crates and the Python package take only fixes and options whose defaults leave positions unchanged, so a 0.2.1 layout gives the same positions on 0.3.0, except an energy run in 2D on a graph as dense as ams, flavor-bi or usair, which `budget: "auto"` now stops earlier.

### Added

- **kosmeo-view is published**: React views of kosmeo's layouts in 2D, 2.5D and 3D, on npm (`kosmeo-view`) and JSR (`@kosmeo/view`), needing `kosmeo` `~0.3.0`; its changes are in [view/CHANGELOG.md](view/CHANGELOG.md). Its versions follow kosmeo's minor; a kit patch is tagged `view-vX.Y.Z`.
- **kosmeo is on JSR**: `@kosmeo/kosmeo` carries the same WebAssembly entries as npm's `kosmeo`, inlined and as files; pages that refuse WebAssembly use npm's plain-JavaScript fallback.
- **graphology graphs lay out directly**: `fromGraphology(graph)` from `kosmeo/graphology` gives the node count, edges and attribute arrays a run takes, and `assignPositions(graph, ids, positions)` writes the result back as `x` and `y`. Plain JavaScript with no dependency, so it works beside every entry.
- **Cytoscape.js lays out with kosmeo**: `cytoscape.use(kosmeo)` from `kosmeo/cytoscape`, then `cy.layout({ name: "kosmeo", preset })`. Nodes keep their bounding boxes clear, and Cytoscape's own `fit`, `animate` and `padding` work as in its built-in layouts.
- **React Flow lays out with kosmeo**: `layoutReactFlow(nodes, edges, { preset })` from `kosmeo/reactflow` returns the nodes with their top-left `position` set, keeping their measured rectangles clear. No dependency and no React.
- **The WebAssembly entries say which build they are**: `backend()` on `kosmeo/wasm`, `kosmeo/asset` and their per-engine forms returns `"wasm"` once `init()` has resolved and `null` before, as the main entry's does.
- **Results report the work an energy move does**: `Chosen::crossing_work` in Rust, `chosen.crossingWork` in JavaScript and `chosen["crossing_work"]` in Python give the crossing candidates a move of an energy preset in 2D gathers on average, counted at create on runs under `budget: "auto"`, which the run's cap is decided on.
- **A gallery of 24 layouts on public datasets**: the README and [kosmeo.dev/gallery](https://kosmeo.dev/gallery/) show each preset in 2D, 2.5D or 3D on a graph it suits, with the options that drew it. The datasets' sources, licences and citations are on [kosmeo.dev/credits](https://kosmeo.dev/credits/).

### Changed

- **Dense energy runs stop earlier**: under `budget: "auto"`, `kosmeo`, `focus`, `grouped` and `springs` in 2D shorten their schedule when a move gathers more than 1.5 times the crossing candidates of a 999-node random graph, to the larger of a 999-node run's work (699 nodes for `springs`, 849 for `grouped`) and a 999-node graph's work per move over the run's own schedule, and `chosen.budget.cut` reports it; on ams (249 nodes, 4,791 edges) `focus` runs 145,914 moves instead of 323,700, in 643 s instead of 1,629 s natively. Runs under that keep 0.2.1's positions, and a large enough number `budget` runs the old full schedule.
- **Bundlers get the WebAssembly as a file**: under the `browser` condition each entry resolves to its asset form, with the plain-JavaScript fallback, so Vite, esbuild and webpack emit the module instead of inlining it. The quickstart says what each bundler needs.

### Fixed

- **The Python package carries its licence**: the source distribution includes `LICENSE` and names it in its metadata.

## [0.2.1] - 2026-12-06

Interaction and speed release: a node drags live with `hide`, `hide` in 3D takes `previous`, `grouped` keeps its group boxes apart and `stress` runs faster. `grouped` gives new positions below 1,000 nodes, and `stress` in 2D from `exactBelow` (1,000) nodes up; stay on 0.2.0 for the old layouts. The crates.io job of 0.2.0 stopped at `kosmeo-energy`, so its crates were published by hand; the release job is fixed.

### Added

- **A node drags live with `hide`**: `drag(node, x, y)` and `release(node, unpin)` work on runs with hidden types wherever `classic` draws in 2D, and `canDrag` says so. A dragged hidden node is held where it is dropped, and nothing else moves.
- **`hide` in 3D takes `previous`**: a warm 3D run keeps its visible nodes where they were and puts the hidden ones one band behind, as a cold run does.

### Changed

- **`stress` moves cost a fraction of what they did**: a kept move updates only the sums of the terms its weights switch on, so the positions stay the same. A 60,000-unit run on a 1,000-node random graph takes 4.5 s instead of 39 s.
- **`stress` runs the floor phase alone in 2D from `exactBelow` nodes up**: 300 moves per node instead of 1,300, as `kosmeo` does from 50 nodes, so a 1,000-node random graph takes 7.2 s instead of 22 s. Its positions change: on that graph 8 % more crossings, 14 % more stress and 13 % fewer nodes on edges.
- **`grouped` keeps its group boxes apart**: regions part as boxes instead of discs, in the start and in the group term; on 54 group pairs of clustered graphs at the default steps, overlapping boxes fall from 14 to 5 at 4.5 % more crossings. `grouped` gives new positions below 1,000 nodes (the sample recipe 23 to 21 crossings; karate 25 to 36 crossings and one node on an edge).

### Fixed

- **Crates publish in dependency order**: the release takes the order from `cargo metadata`, so each crate follows the workspace crates it depends on; CI fails on a wrong order.

## [0.2.0] - 2026-12-05

Layouts release: `focus`, `grouped` and `springs` lay out, seven layouts gain a 3D form, a node drags live and every engine constant is an option. The energy presets give new positions, so hashes pinned on 0.1.x change; `tight` is gone, `spectral`, `compact` and `smooth` are recipes, and `packComponents` with `packGap` is now `pack`. JS `Options` refuse unknown keys and every refusal happens at create, so a misspelled option now throws.

### Added

- **`focus` lays out**: a focus node in the middle and every other node on a ring by hops, degree or PageRank; `chosen.focus` reports `{ node, rings }`.
- **`grouped` lays out**: each group of nodes in a region of its own, by `group`, node type or Louvain communities; `groupBounds` holds one box per group.
- **`focus` and `grouped` scale to 20,000 nodes**: they anneal below 1,000 nodes and are built above, as `orbit` and `islands` are.
- **`springs` lays out**: spring-electrical on the energy engine, from a spectral start; from the lower of `exactBelow` and 5,000 nodes it is drawn as `classic`.
- **Seven layouts have a 3D form**: `ball`, `cone`, `stack`, `onion`, `bubble`, `orbit` and `islands`, by name or as the 2D preset with `dimensions: 3`.
- **`kosmeo`, `stress` and `springs` lay out in 3D**: each anneals its own energy in space, with a ball term that keeps the outline round.
- **`hide` works in 3D**: on cold runs, hidden nodes sit one band behind the visible part, on `layer` -1.
- **A node drags live**: `drag(node, x, y)` and `release(node, unpin)` on the engine, the WASM `Layout` and `runLayout`'s `control`, wherever `classic` draws in 2D (energy presets routed to it included) without `hide`. After done, a drag relaxes only the nodes near it.
- **Engine constants are options**: `tuning` takes 32 keys, each at today's value unless set; `chosen.tuning` reports the keys set.
- **`restarts` keeps the best of several runs**: an annealed energy run (not with `hide`, built or drawn as `classic`) runs from `seed` up and keeps the one of lowest energy, reported in `chosen.restarts`.
- **Errors carry a code and their values**: `LayoutError::code()` and `fields()` in Rust, `code` and `detail` on WASM and Python errors, `isKosmeoError(e)` in JS.
- **Runs report their progress**: `progress()` gives a `fraction` from 0 to 1 and the iterations; Python takes `on_progress=fn`.
- **`runLayout` runs a layout in slices**: it yields to the page, calls `onFrame` with each frame, and gives the same result as a direct run; `signal` aborts, `stop` ends early and `resumeFrom` resumes `classic`.
- **`kosmeo/asset` loads the module as a file**: `kosmeo_bg.wasm` is fetched and compiled while it downloads, instead of decoding inlined base64.
- **Engine entries load fewer engines**: `kosmeo/energy` (the energy presets with `classic` and `multilevel`, 314 KB gzipped), `kosmeo/force` (201 KB) and `kosmeo/layered` (244 KB), against 407 KB for `kosmeo`; `entryOf(name)` names the entry for a preset.
- **A work budget caps a run in machine-independent units**: `budget` takes `"auto"` or a number of units; `chosen.budget` reports the work done.
- **`place: "new"` adds nodes without moving the others**: with `previous`, `classic` keeps every placed node where it was and relaxes only the new ones.
- **`classic` takes its force settings as options**: `hubs`, `clusterSeparation`, `gravity`, `gravityGrows`, `theta` and `pack`, with defaults that keep today's layouts.
- **Edges take weights on `classic`**: `edgeWeights` scaled by `edgeWeightPower`; the networkx and igraph adapters read a weight attribute with `weight=`.
- **More options in the bindings**: `mainNode`, `ringWeight`, `groupWeight`, `dials` and `start` in JS, `engine` to start from an engine instead of a preset, and `layering` for `layered` and `stack`.
- **Results report more of what ran**: `chosen.gravity`, `chosen.goals` (what the layout did with each goal set), `chosen.start`, the node's `group` on `grouped`, `run.engine`, and `kosmeo::engine_of` ahead of a run.
- **`presetDials(name, dimensions)` lists a preset's goals**: each term and `compactness` with the preset's weight; Python `preset_dials`.
- **`compactness` and the `cross` dial reach more engines**: `compactness` sets the force and layered engines' room on one scale, and `cross` sets how long `layered` sweeps crossings.
- **Recipes**: `recipes/` holds 17 JSON files, a preset plus a few options each, checked against their recorded measures in CI.
- **`start: "auto"` picks the start by the graph**: `kosmeo`'s own start, reported in `chosen.start`.
- **A run can be ended early with a clean result**: `run.finish()` ends a run where it stands and leaves `result()` a finished layout; `chosen.stopped` says so.
- **`detail: "fast"` draws the energy presets as `classic` from the lower of `exactBelow` and 5,000 nodes**: the routing used before, for a quick drawing with more crossings.
- **The README and kosmeo.dev show every layout**: a gallery in light and dark, and a home page that lays out three graphs live.

### Changed

- **`kosmeo` draws fewer crossings from 50 nodes up**: it starts from `classic`'s result and removes crossings from it, with no more crossings, overlaps or nodes on edges than `classic` on every graph measured.
- **`kosmeo` is 2.5 to 10 times faster below 1,000 nodes**: a 500-node random graph takes 8.0 s natively instead of 66 s.
- **`kosmeo` and `stress` stay on the energy engine at every size**: from `exactBelow` (1,000) nodes they were drawn as `classic` and now anneal, with fewer crossings and longer runs. From a few thousand nodes runs take long, `stress` longest; a numeric `budget` (2D), `stop` or `detail: "fast"` bounds them.
- **The energy presets give new positions**: the same options and seed give another layout of the same quality.
- **Energy runs animate without jumps**: frames are drawn at the area the run ends at, so the scale steps and the last frame no longer jump.
- **Drawings are tighter on DAG-like graphs**: the energy presets pull far-out nodes in; some runs end with up to 0.3 % more crossings.
- **Grids are drawn without crossings**: a 20 by 20 grid goes from 2,943 crossings to 0.
- **`classic` 3D holds a round form**: unset `gravity` is 0.2 in 3D; `gravity: 0.05` gives the earlier layouts.
- **`layered` and `tree` wrap drawings far wider than tall**: past 4:1 they are cut into panels or bands, so they fill the frame; `subtreeRows: false` keeps one row.
- **`stack` and `layered` are faster on graphs without real direction**: layers follow hops from the root, so a large random graph takes seconds instead of minutes, with fewer crossings.
- **Framed runs and coarse-level frames no longer jump**: frames ease into the frame's turn and keep the finest level's scale, and a done run's last frame is its result.
- **Large force layouts stop at the work budget**: `classic` and `multilevel` plan `"auto"` across their levels; a large numeric `budget` restores the old behaviour.
- **One name per meaning for weights**: edge weights are `edgeWeights`, term weights `term_weights`; JS `weights` and Python `weights=` are gone.
- **`packComponents` and `packGap` are one option, `pack`**: `packComponents: false` becomes `pack: null`, and `packGap: g` becomes `pack: g`.
- **`chosen.engine` names the force engine `"force"`**: `"multilevel"` stays the preset and Cargo feature name.
- **`shape: "triangle"` points its apex up**: runs with it give new positions.
- **Trivial graphs are placed at create**: 0 or 1 node, and a graph without edges on the energy and force presets, are done before the first step.
- **Python takes edges as any pairs**: lists and numpy rows as well as tuples.
- **Rust `LayoutOptions` gains `classic`'s force options, and `Engine` gains `progress()`**: struct literals and outside `Engine` implementations must add them.
- **`kosmeo/wasm` resolves to `wasm.js`**: the same API; types come from `wasm.d.ts`.
- **Every refusal happens at create**: `step` and `result` never fail for a run that started.
- **JS `Options` refuse unknown keys and wrong types**: a misspelt option throws a `TypeError`, a value of the wrong type a `KosmeoError` with code `InvalidOption`.
- **More inputs are refused instead of ignored**: a `main_node` past the last node on every preset, type indices past `types`, a hidden type that nothing carries, and a 3D name with `dimensions: 2`.
- **Rust 1.99.1 builds kosmeo**: `rust-version` is 1.99.1.

### Removed

- **`tight` is gone**: `kosmeo` with `compactness: 1` gives the same look.
- **`spectral`, `compact` and `smooth` are recipes**: the names return `UnknownPreset` pointing to `recipes/<name>.json`.

### Fixed

- **`bubble` stays in proportion on deep trees**: a 1,000-node tree 29 levels deep spans 480 edge lengths instead of about 7 million.
- **Results no longer end with overlapping nodes**: a projection cut short by its budget still removes them.
- **3D `thickness` stays within 0 to 1**: it reached 1.073 on large graphs.
- **`exact_below` sets the energy engine's exact mode too**: up to 5,000 nodes; it switched at 1,000 whatever was set.
- **A chosen `start: "planar"` stays planar from 1,000 nodes**: the large-graph start replaced it.
- **Barnes-Hut never takes a cell that holds the node as one body**: the force on that node could come out up to 97 % wrong.
- **Python refuses bad pairs and names with the usual codes**: `ValueError` with `InvalidOption` or `UnknownName` instead of `TypeError` or `OverflowError`.
- **The networkx and igraph adapters pass `edge_types=` on**: it failed with a `TypeError` before.
- **A refused `frame` names the side that fails**: it reported the other side's value.

## [0.1.5] - 2026-12-03

Fix release: the findings of the 0.1.0 review fixed, and documentation that matches what is built. Three things behave differently: `most_hidden_nodes` and `most_hidden_edges` outside 0 to 1 are refused, 3D `multilevel` layouts with `pinned` nodes take different steps, and the npm entry throws on a failed WASM load instead of switching to the JS build.

### Changed

- **The npm entry falls back to JavaScript only where WebAssembly is refused**: `init()` first checks that the page allows WebAssembly. A Content-Security-Policy refusal or a missing `WebAssembly` still loads the JS build. Any other load failure (a bad `input`, a link error) now throws from `init()` instead of running the JS build 1.8 to 2.4 times slower.
- **The docs list what is built**: the README, kosmeo.dev and the API docs describe `layered`, `tree`, `radial`, `balloon` and `circle` as layouts, not planned ones. `springs`, `focus` and `grouped` remain planned, and 3D is stated as `classic` and `multilevel` only.
- **The shared test graphs are published**: `docs/test-graphs.md` defines the ladder and both graph families, with test vectors.
- **Package homepages point to kosmeo.dev**: on crates.io, npm and PyPI.

### Fixed

- **`most_hidden_nodes` and `most_hidden_edges` are checked**: a value outside 0 to 1, or not finite, returns `LayoutError::OptionOutOfRange`; before, NaN left every type ineligible without a message.
- **Pinned nodes leave the step size alone in 3D `multilevel`**: their forces no longer count in the energy that sets the adaptive step, as in `classic`.
- **`drawn_reason` names `exact_below`**: energy presets drawn as `classic` say they switch at `exact_below` nodes, not at a fixed 1,000.
- **The TypeScript docs list every field**: `hidden`, `hideCandidates` and `hiddenTypes` include `eligible`, and `chosen` includes `circle.lift` and `tree.direction`.
- **The WASM build swaps the package in place**: `build-wasm.ps1` and `build-wasm.sh` replace `pkg` by a rename again, copying over it only when the folder is held open, put the old package back if the swap fails, accept an `--out-dir` with a trailing slash and keep a caller's `RUSTFLAGS`.
- **The local CI scripts match CI**: `ci-local.sh` and `ci-local.ps1` run from any folder and, with `--full`, include the Python lint and type checks.
- **Build output stays out of git**: the maturin-built `_kosmeo.pyd` is untracked and ignored.

## [0.1.4] - 2026-12-02

Release tooling only; the library is unchanged from 0.1.3.

### Fixed

- **CI/release:** the `cargo test` job and the sdist build run on Python 3.13 (abi3-py313 implies a 3.13 minimum; the runner default 3.12 failed the build), and the `ty` check runs pinned (`ty==1.0.0`) with the test and adapter dependencies present.

## [0.1.3] - 2026-12-02

Release tooling only; the library is unchanged from 0.1.2.

### Fixed

- **Docs deploy:** the Pages workflow installs `uv` before `uvx zensical build`, and calls `zensical build` without `--site-dir` (the option doesn't exist in zensical 0.1.x; the default `site/` output is what the upload step expects).
- **CI:** the generated docs assets (`docs/stylesheets/`) are excluded from the typos check, and the Python lint job pins `ruff@0.17.6` so CI doesn't drift with upstream releases.

## [0.1.2] - 2026-12-02

Release tooling only; the library is unchanged from 0.1.1.

### Fixed

- **CI:** the `dtolnay/rust-toolchain` action is pinned to `@v1` with the compiler passed as the `toolchain:` input (version tags like `@1.100.1` don't exist on the action), and the workflows no longer declare duplicate `with:` keys.
- **Release/publish:** `scripts/*.sh` keep their executable bit in git, and the workflows invoke `build-wasm.sh` via `bash` so a lost mode bit can't fail the job.
- **Docs deploy:** the Pages workflow installs `uv` before running `uvx zensical build`.

## [0.1.1] - 2026-12-02

Identical to 0.1.0 apart from the items below.

### Added

- **Website:** documentation on GitHub Pages at [kosmeo.dev](https://kosmeo.dev), built with Zensical from the shared design tokens (blue and orange, dark first).

### Changed

- **Python support is 3.13 to 3.15** (was 3.12 and later): `requires-python = ">=3.13,<3.16"`, abi3 wheels build with `abi3-py313`, CI tests 3.13, 3.14 and 3.15.

### Fixed

Verifies releases on npm, pypi and crates again after the repository got reinitialised with SHA256.

## [0.1.0] - 2026-12-02

Energy engine release: the energy engine runs in Rust, in the browser (WASM) and in Python; the multilevel and layered engines and the planned layouts report that they aren't built yet. The planar-start presets need their start passed in as positions until the planar start is ported.

### Added

- **Eight presets are named**: `classic`, `kosmeo`, `tight`, `spectral`, `compact`, `smooth`, `stress` and `multilevel`, plus seven planned layouts. Each returns `LayoutError::NotImplemented` until its engine is built.
- **The force engine runs `classic` and `multilevel`**: coarsening by matching with Barnes-Hut forces; `classic` is ForceAtlas2 with grafeo-ui's settings and seed spiral, `multilevel` is sfdp-like. Natively they finish in 0.2 to 1.8 s on the shared ladder (1,000 to 9,001 nodes).
- **`classic` takes a warm start**: `previous` (NaN for new nodes), `pinned`, `anchor` and `moveKind` (`"change"`, a mean move of at most 0.5 edge lengths, or `"hide"`, 1.5); the result stays in the caller's coordinates, pinned nodes keep their exact positions and new nodes start in rings around the anchor or beside their placed neighbours. In WASM, 20 to 50 new nodes join a 1,000-node graph in 8 to 12 ms and a 9,001-node graph in about 40 ms.
- **Layouts fit a frame as drawn**: `frame` (WASM `frameWidth` and `frameHeight`) turns the layout's main axis onto the frame's long side, stretches it at most 1.09 towards the frame's aspect and pulls the outer 1 % of nodes in; `pushCap` optionally separates node circles as drawn. With a frame, `result()` skips the full measures unless `measures` asks for them.
- **Pages that refuse WebAssembly still lay out**: the `kosmeo` entry falls back to a plain-JavaScript build of the same engine (wasm2js) when instantiating the module fails, with byte-identical positions; `backend()` reports `"wasm"` or `"js"`, and `kosmeo/js` imports the JS build directly. It is 266 KB gzipped and 1.8 to 2.4 times slower than WASM (9,001 nodes: 1.3 s against 0.7 s).
- **Isolated nodes stay near the graph**: `classic` and `multilevel` pack smaller components and isolated nodes in to one edge length outside the main body, so a few strays no longer shrink the drawing when it is fitted to a view (`multilevel` at 9,001 nodes: median drawn edge 10 px to 111 px).
- **networkx and igraph graphs lay out directly**: `kosmeo.networkx.layout(G)` returns a networkx `pos` dict and `kosmeo.igraph.layout(g)` an `igraph.Layout`, with node sizes and edge types read from named attributes; install with `kosmeo[networkx]` or `kosmeo[igraph]`.
- **`init()` is quick**: the inlined module is decoded by `Uint8Array.fromBase64` or a plain loop, which cut `init()` from about 50 ms to 17 to 20 ms in Node.
- **`result()` is bounded**: the projection and the measures spend at most `result_budget` candidate checks (default 4,000,000), so a caller's time cap holds; `measures.partial` marks counts cut short.
- **Large graphs on energy presets lay out quickly**: from 1,000 nodes up, `kosmeo`, `tight`, `spectral`, `compact` and `smooth` hand the graph to the force engine instead of running for minutes.
- **Large graphs start from Pivot MDS**: `Start::Pivot` (Pivot MDS refined by stress SGD), and stress pairs of edges plus 50 pivots above 1,000 nodes (0.9 MB at 9,001 nodes instead of 162 MB).
- **Layouts are byte-identical on every platform**: native, WASM and Python give the same positions for the same input and seed; `kosmeo_core::math` replaces the platform's math functions, and CI compares native against WASM.
- **WASM takes an options object**: `new Layout(nodeCount, edges, options)` with `Options` (preset, seed, captions, size, edgeLength, compactness, motion, maxIterations, resultBudget); the Python binding takes the same keyword arguments.
- **Layouts with a 3D form have a 3D name**: `orbit`, `stack`, `cone`, `onion`, `bubble`, `islands` and `ball` are aliases for `focus`, `layered`, `tree`, `radial`, `balloon`, `grouped` and `circle` with `dimensions: 3`; either form works.
- **The energy engine runs in Rust**: annealing over the weighted terms with the size floor grown until there is room, the spectral start, the hard projection and the measures; `spectral` and `stress` lay out on their own, the planar-start presets take their start as positions. On the lab's test graphs (15 to 36 nodes) a layout takes 0.4 to 2.6 s, 120 to 290 times faster than the Python prototype, with the same results for `kosmeo`.
- **Input is checked**: an edge naming a missing node or an array of the wrong length is refused with the index and the lengths involved.
- **Options are checked**: `compactness` outside 0 to 1, `floor_cap` below 1, a non-positive `edge_length` or rectangle aspect, and a non-finite start or weight are refused with `LayoutError::OptionOutOfRange`. Options the energy engine doesn't honour yet (`dimensions: Three`, `previous`, `pinned`, `main_node`, hidden types, `max_iterations`) return `LayoutError::Unsupported`, and graphs over 20,000 nodes return `LayoutError::TooLarge`.
- **Dials turn the preset's weight**: a dial of 0.5 keeps the preset's own weight, and a term the preset switches off stays off (design section 2.3).
- **The WASM package builds**: `scripts/build-wasm.sh` produces `kosmeo` with the module inlined as base64, 87 KB gzipped; `new Layout(nodeCount, edges, preset, seed, captions?, compactness?)` steps the energy engine, and `result()` returns the projected positions, crossings, overlaps and missed goals.
- **Python bindings build**: `kosmeo.layout(node_count, edges, preset, seed, ...)` with captions, edge types, start, dials, weights and compactness, for Python 3.12 and later.

---

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
