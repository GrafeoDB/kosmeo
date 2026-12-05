# Changelog

All notable changes to kosmeo, graph layout for node-link views.

## [0.2.0] - 2026-12-05

Layouts release: `focus`, `grouped` and `springs` lay out, seven layouts gain a 3D form, a node drags live and every engine constant is an option. The energy presets give new positions, so hashes pinned on 0.1.x change; `tight` is gone, `spectral`, `compact` and `smooth` are recipes, and `packComponents` with `packGap` is now `pack`. JS `Options` refuse unknown keys and every refusal happens at create, so a misspelled option now throws.

### Added

- **`focus` lays out**: a focus node in the middle (`mainNode`, else the top node by PageRank) and every other node on a ring by hops, degree or PageRank (`focusRings`); `chosen.focus` reports `{ node, rings }`. Its nodes sit 0.003 to 0.072 edge lengths off their ring.
- **`grouped` lays out**: the nodes of one group in a region of their own, the groups taken from `group`, else the node type, else Louvain communities; `chosen.grouped` reports `{ source, groups }` and `groupBounds` one box per group.
- **`focus` and `grouped` anneal below 1,000 nodes and are built above**: a 300-node layout takes 71 to 280 s natively, most of it in exact crossing counts. From 1,000 nodes to the 20,000-node limit they are built as `orbit` and `islands` are, in the plane (rings placed apart; each group laid out with `classic`, the groups placed apart), in 0.25 s and 2.2 s at 20,000 nodes, with `drawnReason` saying so and about 7 to 10 times `classic`'s crossings.
- **`springs` lays out**: spring-electrical on the energy engine, every pair repelling and edges pulling short from a spectral start; the classic force-directed look. From `exact_below` nodes it is drawn as `classic`, and with `detail: "full"` it returns `LayoutError::TooLarge` there, as its repel term compares every pair.
- **Seven layouts have a 3D form**: each is a preset on the same call, by its 3D name or as its 2D preset with `dimensions: 3`, with `edgeLength` as the edge length and `size` as the sphere radius. The forms refuse `frame`, `previous`, `pinned`, `anchor`, `place` and a numeric `budget` with `Unsupported`, naming the 3D form.
- **`ball` lays out in 3D**: the `ball` preset (`circle` with `dimensions: 3`) puts every node on one sphere along a spiral in the circle's ring order, so neighbours in the order stay neighbours.
- **`cone` lays out in 3D**: the `cone` preset (`tree` in 3D) puts each depth one edge length below the last and its nodes on a ring around the root's axis, spaced as `radial` spaces its rings.
- **`stack` lays out in 3D**: the `stack` preset (`layered` in 3D) puts each layer on a plane one edge length below the last, its order folded into a square grid, so a layer of w nodes is about sqrt(w) wide.
- **`onion` lays out in 3D**: the `onion` preset (`radial` in 3D) puts each depth on a sphere around the root, each subtree in a patch of its parent's patch sized by the subtree.
- **`bubble` lays out in 3D**: the `bubble` preset (`balloon` in 3D) puts each node's children on a sphere around it, facing away from its parent, each subtree inside a sphere of its own.
- **`orbit` lays out in 3D**: the `orbit` preset (`focus` in 3D) puts the focus node at the centre and every other node on a shell by hops, degree or PageRank (`focusRings`); `chosen.focus` reports `{ node, rings }`. It runs up to the 20,000-node limit, as `focus` in 2D does.
- **`islands` lays out in 3D**: the `islands` preset (`grouped` in 3D) lays each group out in a ball of its own with `classic` 3D and places the balls by how the groups link, at least one edge length apart; `groupBounds` holds 6 floats per group. It runs up to the 20,000-node limit, as `grouped` in 2D does.
- **`kosmeo`, `stress` and `springs` lay out in 3D**: with `dimensions: 3` each anneals its own energy with a third coordinate, node-edge and edge-edge clearance in space taking the place of crossings, without overlaps. On random graphs of 100 to 1,000 nodes `kosmeo` 3D leaves 0 to 50 nodes on edges where `classic` 3D leaves 36 to 654, in about twice the time of its 2D run.
- **3D energy layouts hold a round outline**: a ball term, the 3D counterpart of `shape`, charges each node past the radius of the ball the layout fills, and the `shape` dial or raw weight sets it. On a random 60-node graph in three components the smallest principal spread over the largest rises from 0.16 to 0.76 on `springs` and from 0.22 to 0.75 on `stress`, with no overlaps.
- **`hide` works in 3D**: on every preset, cold runs only, each hidden node sits at its visible neighbours' centre in x and y, one band (2 `edgeLength`) behind the visible part in z, on `layer` -1. `hide: "auto"` picks the type 2.5D would, from a 2D layout of the whole graph first; `previous` with `hide` in 3D is refused (`Unsupported`).
- **A node drags live**: `drag(node, x, y)` on the engine, on the WASM `Layout` and through `runLayout`'s `control` holds a node at the pointer in every later frame and the result; `release(node, unpin)` ends the drag and can free a pin. After done, a drag reopens a relax of at most 100 iterations over the nodes up to 3 hops away and leaves every other node where it was drawn; only `classic` in 2D drags, reported by `chosen.drag` and `Layout.canDrag`, and elsewhere both calls throw `Unsupported`.
- **Engine constants are options**: `tuning` takes an object of 32 keys to numbers (`{ dragHops: 2 }` in JS, `tuning={"drag_hops": 2}` in Python, the `Tuning` struct in Rust), from the warm-start rings and the force engine's coarsening to the anneal schedule, the clearances and the measures' gaps; every key keeps today's value unless set, so default layouts keep their bytes. A key outside the table or a value outside its range is `OptionOutOfRange`, `chosen.tuning` reports the keys set away from their default, and the API docs list every key with its default and range.
- **`restarts` keeps the best of several runs**: the energy presets in 2D and 3D run from `seed` up to `seed + restarts - 1` and keep the run of lowest energy, reported in `chosen.restarts` as `{ runs, kept }`. The other layouts and `hide` refuse more than one run with `Unsupported`.
- **Errors carry a code and their values**: `LayoutError::code()` names the variant and `fields()` gives its values. The WASM constructor throws an `Error` named `"KosmeoError"` with `code` and `detail` (`isKosmeoError(e)` in both npm entries, typed in `index.d.ts`); Python exceptions keep their type and gain `code` and `detail`. Options of the wrong shape or type have the code `InvalidOption`.
- **Runs report their progress**: `Engine::progress()` gives `fraction` (0 to 1, never falling, exactly 1 once done), `iterations`, `expected_iterations` and the force engine's `level` and `levels`. WASM has `run.progress()`; Python `kosmeo.layout(..., on_progress=fn)` calls `fn(fraction)` after every batch of steps.
- **`runLayout` runs a layout in slices**: `runLayout(nodeCount, edges, options, { sliceMs, onFrame, frameMs, frames, signal, resumeFrom })`, exported by `kosmeo`, `kosmeo/wasm` and `kosmeo/js`, steps one force iteration or one to 16 annealing moves at a time (sized from the clock), yields every `sliceMs` (6), calls `onFrame({ positions, progress })` at most every `frameMs` (100) and at each level change, and resolves to the same result bytes as a direct run at any slicing. An abort rejects with an `AbortError`, `resumeFrom` restarts `classic` from the shown positions within `moveKind` `"change"`'s cap, and the run is freed on done, abort and error.
- **`kosmeo/asset` loads the module as a file**: the WASM build with `kosmeo_bg.wasm` beside its glue, fetched by `init()` with `WebAssembly.instantiateStreaming` (falling back to `arrayBuffer()` where the server's MIME type is not `application/wasm`), instead of decoding about 1 MB of inlined base64. It exports the same API as `kosmeo/wasm`, `runLayout` included, and gives the same bytes.
- **Engine entries load one engine each**: `kosmeo/energy` (the energy presets plus `classic` and `multilevel`, 314 KB gzipped), `kosmeo/force` (201 KB) and `kosmeo/layered` (244 KB), against 407 KB for `kosmeo`, each with `/wasm`, `/asset` and `/js` forms. A preset of another engine throws `EngineNotEnabled` naming the entry that draws it, and `entryOf(name)` from `kosmeo/entries` names it ahead.
- **`mainNode` is an option of the bindings**: WASM `mainNode` and Python `main_node` set the middle of `focus` and the root of the tree layouts.
- **`ringWeight` and `groupWeight` set the `focus` and `grouped` terms**: Rust `ring_weight` and `group_weight`, WASM and Python alike, finite and at least 0; unset, they keep 50,000 and 10,000,000 and the same positions.
- **`grouped` reports each node's group**: `LayoutResult::group`, WASM `result.group` (a `Uint32Array`) and Python `group` give the index of the node's box in `groupBounds`; `None` or `null` for the other presets.
- **A run names its engine**: WASM `run.engine` gives `"energy"`, `"force"` or `"layered"` for the engine that lays the graph out, after routing.
- **`kosmeo::engine_of(options, node_count)` names the engine before a run**: the same name as `chosen.engine`, from the same routing as `create_layout`.
- **A work budget caps a run in units the same on every machine**: `budget` takes `"auto"` (the default, 92,000,000 force evaluations on `classic` and `multilevel`) or a whole number of units (force evaluations, or annealing moves on the energy presets; from 50 nodes `kosmeo`'s `classic` start takes a quarter of them); Rust `WorkBudget`, WASM `budget` and Python `budget=`. `chosen.budget` reports `{ units, planned, auto, cut }`, the progress fraction counts the same units, and the layered presets refuse a number with `Unsupported`.
- **`place: "new"` adds nodes without moving the others**: with `previous`, `classic` keeps every node that has a previous position bit for bit in every frame and in the result, whatever layout drew it, and relaxes only the new nodes (at most 100 iterations, 0.3 to 103 ms natively for 20 to 50 new nodes on 100 to 9,001 nodes), each placed within 2 edge lengths of its origin (the anchor, else its first kept neighbour, else its seed) and then moved apart from nodes it overlaps; until the relax is done, frames show each new node at its origin, so the caller tweens it out from there. Rust `Place`, WASM `place` and Python `place=`, reported in `chosen.place`; with `hide`, kept hidden nodes stay too and `chosen.hide.relayout` is `null`; refused with `Unsupported` off 2D `classic` and with `OptionOutOfRange` without `previous`.
- **`classic` takes its force settings as options**: `hubs` (`"neutral"`; `"outside"`, hubs pushed outward; `"centre"`, hubs drawn in), `clusterSeparation` (0 to 1, 1 is logarithmic attraction), `gravity` (`"auto"`, 0.05, or a number), `gravityGrows`, `theta` (0.9), `pack` (1 edge length; `null` for no packing). The defaults are the values used so far, so default layouts keep their bytes.
- **Edges take weights on `classic`**: `edgeWeights` (a `Float32Array`; Python `edge_weights=`, Rust `GraphInput::edge_weights`), scaled by `edgeWeightPower` (1); the networkx and igraph adapters read a named edge attribute with `weight=`. Other engines refuse weights with `Unsupported`.
- **`chosen.gravity` reports the gravity used**: `{ value, auto }` on `classic` (by default 0.05 in 2D, 0.2 in 3D, and `true`), `null` on the other engines.
- **`chosen.goals` reports what a layout did with the goals set**: `{ honoured, fixed, ignored }` lists the dials, weights, `compactness` and `shape` the options set, by what the layout that drew it did with each (applied, met by construction, or not applied); an energy preset drawn as `classic` (`springs` from `exactBelow` nodes, or with `detail: "fast"`) shows a `cross` dial as ignored. Python `chosen["goals"]`.
- **`engine` starts from an engine instead of a preset**: `"energy"`, `"force"` or `"layered"` lays out with that engine's neutral settings (`kosmeo`, `classic`, `layered`); with a preset, the preset must be that engine's (`InvalidOption`). Python `engine=`.
- **JS takes `dials`**: an object of term names to 0 to 1 (`{ cross: 0.8 }`), the same dials and scale as Rust and Python.
- **`presetDials(name, dimensions)` lists a preset's goals**: every term then `compactness`, with the preset's own weight and whether it is honoured, fixed or ignored; Python `kosmeo.preset_dials`, Rust `kosmeo::preset_dials`. The goals table in the API docs is built from it, and each fixed goal a measure can check is checked by a test.
- **`layering` picks how `layered` and `stack` form layers**: `"auto"` (the default), `"longest-path"` or `"breadth"` (hops from each component's root); `chosen.layering` reports the one used. Python `layering=`.
- **`compactness` reaches the force and layered engines**: on one scale everywhere (1 the tightest, 0 about nine times the area), it sets the force engine's room cap and the layered engine's L, in 2D and 3D. Unset, layouts are byte-identical; `presetDials` gives the compactness the default equals (about 0.05 on the force engine, 0.38 on the layered engine for nodes without a size).
- **`cross` dial reaches `layered`**: it sets how long the crossing sweeps run, from 0.2 to 1 about 15% fewer crossings summed over 15 test graphs, fewer on 14 of them.
- **Recipes**: `recipes/` holds 17 JSON files, each a preset plus a few options to copy or load: one per standard layout with its main dials spelled out, plus `spectral`, `compact`, `smooth`, `tree-tidy` and `tree-compact`. `cargo run --release -p kosmeo-test-graphs --example recipes` lays each out on its test graphs and fails on crossings, overlaps or nodes on edges more than 5 % (or 1) above its recorded ones, in CI and before each release.
- **JS takes `start`**: `Options.start` is `"preset"` (the default), `"auto"`, `"spectral"`, `"planar"` or `"pivot"`, the names Python's `start` takes.
- **`start: "auto"` picks the start by the graph, and `chosen.start` reports it**: `kosmeo`'s own start. Below 50 nodes the planar start; from 50 `classic`'s result, refined; a forest the planar start, keeping no move that adds a crossing. `chosen.start` (Python `chosen["start"]`) is `{ name, area, reason }` on the energy presets.
- **A run can be ended early with a clean result**: `run.finish()` (Rust `Engine::finish`) ends a run where it stands, takes its last scale step and leaves `result()` the finished layout of the work done, with no overlaps; from 50 nodes `kosmeo` returns its `classic` start instead when that crosses less. `chosen.stopped` reports `{ early, fraction }`, and `runLayout`'s `stop` signal resolves with that result. A gnm-1000 `kosmeo` stopped at 10 % has 91,862 crossings against `classic`'s 114,903.
- **`detail: "fast"` draws the energy presets as `classic` from `exactBelow` nodes**: the routing `detail: "auto"` used before (`focus` and `grouped` excepted), for a quick drawing with more crossings.
- **The README and kosmeo.dev show every layout**: a gallery drawn by kosmeo in light and dark, and a home page that lays three graphs out live in the browser.

### Changed

- **`classic` 3D holds a round form**: unset `gravity` is 0.2 in 3D (0.05 in 2D), so the smallest principal spread over the largest rises from 0.26 to 0.48 on karate and from 0.71 to 0.87 on a 200-node clustered graph, with lower stress on both. `classic` 3D and `islands` layouts change; `gravity: 0.05` gives the earlier ones.
- **`kosmeo` draws fewer crossings from 50 nodes up**: it starts from `classic`'s result and removes crossings from it. Paired medians over 5 seeds against 0.1.5: 0.93 on a 100-node random graph, 0.80 at 200, 0.75 at 500, 0.79 on a 500-node DAG and 0.61 on a 1,000-node clustered graph; below 50 nodes crossings are level (sample 7, karate 11). On every graph and seed measured it has no more crossings, overlaps or nodes on edges than `classic`.
- **`kosmeo` is 2.5 to 10 times faster below 1,000 nodes**: natively a 100-node random graph takes 1.0 s instead of 4.8 s, 200 nodes 2.1 s instead of 18.8 s, 500 nodes 8.0 s instead of 66 s. WASM takes 1.8 to 2.1 times as long.
- **Grids are drawn without crossings**: a 20 by 20 grid goes from 2,943 crossings to 0.
- **Energy runs animate without jumps**: each frame `positions()` gives is drawn at the area the run ends at, growing smoothly while it learns that area, so the scale steps and the last frame no longer jump. The last frame moved a median of 2.5 to 8.4 edge lengths on 100 to 1,000 nodes, now 0.2 at most; `result()` is unchanged.
- **Drawings are tighter, with fewer far-out nodes on DAG-like graphs**: without a frame, the energy presets (`focus` excepted) pull the few nodes far past the rest in towards it, as far as that adds no crossing, overlap or node on an edge. On a 500-node DAG the farthest node sits 2.7 to 3.1 median radii out instead of 4.0 to 5.8; some runs end with up to 0.3 % more crossings.
- **`kosmeo` and `stress` stay on the energy engine at every size**: from `exactBelow` (1,000) nodes they were drawn as `classic`; now `kosmeo` does its full crossing work there, so a 1,000-node random graph has 79,573 crossings instead of 114,903 and takes 18.9 s natively (39.9 s in WASM) instead of 0.1 s. From a few thousand nodes runs take long, `stress` longest: a numeric `budget`, `stop` or `detail: "fast"` (the old routing) bounds them; `springs` still goes to `classic` from `exactBelow`.
- **The energy presets give new positions**: the same options and seed give another layout of the same quality, and the recipes' recorded measures moved within their seed spread.
- **`layered` wraps a drawing far wider than tall**: past 4:1 it is cut into panels stacked like lines of text, so it fills the frame. A 500-node DAG goes from 13:1 to 1.3:1 with the same crossings; the 9,001-node test graphs go from about 900:1 to 1.3:1.
- **`tree` bands a drawing far wider than tall**: past 4:1 (three times the frame's aspect) a root's subtrees are wrapped into bands under it, and `subtreeRows` defaults to `"auto"`; `chosen.subtreeRows.reason` says `"wide"`, `"auto"` or `"on"`. dag-500 goes from 18:1 to 1.3:1, and the 9,001-node test graphs from between 460:1 and 690:1 to 1.4:1; `subtreeRows: false` keeps one row.
- **`stack` and `layered` on graphs without real direction are faster with far fewer crossings**: where more than a tenth of the edges close cycles, layers follow hops from the root; on a 9,001-node random graph `layered` takes 0.5 s instead of over 2 minutes, with 4.7 times fewer crossings (10 times on a graph with communities). DAGs keep the longest path, and `cone` and `stack` grow in height with their width (as tall as their widest ring or grid is wide in radius).
- **One name per meaning for weights**: edge weights are `edge_weights` (JS `edgeWeights`), term weights `term_weights` (Rust, Python; JS has `dials` only); JS `weights` and Python `weights=` are gone.
- **`chosen.engine` names the force engine `"force"`**: `"multilevel"` stays the name of the preset and the Cargo feature.
- **JS `Options` refuse unknown keys**: a misspelt or removed option throws a `TypeError` in strict-mode code (every ES module) instead of being dropped; `weights` throws `InvalidOption`, naming `edgeWeights`.
- **`shape: "triangle"` points its apex up**: positions use y-up axes on every preset, and the triangle was defined for a y-down screen, so it drew apex-down. Runs with `shape: "triangle"` give new positions; other shapes are unchanged.
- **Coarse-level frames keep the drawing's scale**: on `classic` and `multilevel`, frames drawn on a coarse level use the finest level's scale and centre, so the largest jump at a level change drops from 0.3 to 0.5 edge lengths to 0.01. `result()` is unchanged; nodes merged on a coarse level share a spot in its frames.
- **Framed runs no longer jump at the end**: a framed `classic`, `multilevel` or energy run's result is turned onto the frame's long side at a fixed point of the run, and the frames ease into that turn. Framed runs of these presets give new positions; before, the last frame jumped by 14 to 90 degrees to the result.
- **A done run's last frame is its result**: once `step` reports done, `positions()` holds `result()`'s positions on `classic`, `multilevel` and the energy presets, in 2D and 3D, so a caller drawing frames ends on the result.
- **Python takes edges as any pairs**: `edges`, `captions` and a `start` of points accept lists (as JSON loads them) and numpy rows as well as tuples. Before, `kosmeo.layout(3, [[0, 1], [1, 2]])` raised a `TypeError`.
- **Rust `LayoutOptions` gains `classic`'s force options**: `hubs`, `cluster_separation`, `gravity`, `gravity_grows`, `edge_weight_power`, `pack` and `theta` sit flat on `LayoutOptions`, as in WASM and Python. A struct literal without `..Default::default()` must name them.
- **`packComponents` and `packGap` are one option, `pack`**: a number packs the other components that many edge lengths outside the main body (1 by default), `null` (Python `None`) leaves them unpacked, with the same name in Rust, WASM and Python. `packComponents: false` becomes `pack: null`, and `packGap: g` becomes `pack: g`.
- **The Rust `Engine` trait gains `progress()` and `Step` gains `fraction`**: an `Engine` implemented outside kosmeo, or a `Step` built by hand, no longer compiles until it adds them.
- **Trivial graphs are placed at create**: 0 or 1 node on every preset (a single node at the origin), and a graph without edges on the energy and force presets (on the seed spiral, sized to the target area), give a run that is done before its first step. Before, an edgeless graph ran the full schedule, and the force engine pulled its nodes onto one ring.
- **A `main_node` past the last node is refused on every preset**: `create_layout` returns `OptionOutOfRange`; the layered presets and `circle` ignored it before.
- **An option of the wrong type is refused**: an `Options` field given another type (a string `seed`, a number for `treeDirection`), or an integer field given a value outside 0 to 4,294,967,295 or with a fraction (`seed = -1`, `seed = 1.5`), throws a `KosmeoError` with code `InvalidOption` and `detail` `{ option, expected }`. Before, the generated setters coerced it (`seed = -1` to 4,294,967,295, any string to `true`), which changed the layout without an error.
- **`kosmeo/wasm` resolves to `wasm.js`** (was `kosmeo.js`): the same API, with the type checks above. Types come from `wasm.d.ts`.
- **Large force layouts stop at the work budget**: `classic` and `multilevel` plan `"auto"` across their levels, coarse levels first, so a run that fits the budget keeps its positions (9,001 nodes at 4 edges per node fit) and a 20,000-node graph ends at about 92,000,000 evaluations instead of running every level to its cap. A large numeric `budget` restores the old behaviour.
- **Every refusal happens at create**: `step` and `result` never fail for a run that started; a sweep of accepted option sets on every preset checks it in the tests and in `check-options.ts`.

- **A hidden type that nothing carries is refused**: `hide: { node: X }` (or `edge`) where no node (or edge) has type `X` throws `InvalidOption` naming `X`; it hid nothing before.
- **Type indices past `types` are refused**: with `types` given, a `nodeType` or `edgeType` value past its last name throws `OptionOutOfRange` (Python `node_types`, `edge_types`).
- **A 3D name with `dimensions: 2` is refused**: `preset: "ball"` with `dimensions: 2` throws `Unsupported` naming `dimensions` and `ball`, where it drew the 2D form; unset, a 3D name still implies 3.
- **Rust 1.99.1 builds kosmeo**: `rust-version` is 1.99.1, down from 1.100.0.

### Removed

- **`tight` is gone**: `kosmeo` with `compactness: 1` gives the same look.
- **`spectral`, `compact` and `smooth` are recipes**: 12 presets remain, and the three names now return `UnknownPreset` pointing to `recipes/<name>.json`. The `spectral` recipe lays out as the preset did; `compact` and `smooth` start from the centred planar start, so their crossings move (home sample 13 to 8 and 14 to 13, karate 12 to 15 and 14 to 17).

### Fixed

- **`bubble` stays in proportion on deep trees**: a 1,000-node tree 29 levels deep spans 480 edge lengths instead of about 7 million, within 1.5 times what `balloon` takes in 2D.
- **Results no longer end with overlapping nodes when the projection runs out of budget**: a cut-short projection finishes with box-only passes within the same budget (springs and spectral at 999 nodes: 7 to 84 overlaps before, 0 now).
- **3D `thickness` stays within 0 to 1**: `Measures::thickness` is the shortest of the three principal extents over the longest. Before, it took the extents along the axes of least and most variance, and its mean over five seeds reached 1.073 on a clustered 20,000-node graph.
- **`exact_below` sets the energy engine's exact mode too, up to 5,000 nodes**: below the lower of the two every stress pair and the preset start apply, from it edges plus 50 pivots and the pivot start (the cap keeps the hop table from growing to about 800 MB at 20,000 nodes). Before, the energy engine switched at 1,000 nodes whatever `exact_below` said.
- **A chosen `start: "planar"` stays planar from 1,000 nodes**: before, the large-graph start replaced it. The planar start caps its own work: 0.4 to 1.0 s natively up to 20,000 nodes.
- **Barnes-Hut never takes a cell that holds the node as one body**: the per-node walk (3D `multilevel`, `place: "new"`, and a `theta` above 0.71 in 2D) could, and the force on that node came out up to 97 % wrong. The per-leaf walk of plain `classic` already opened such cells.
- **`progress().iterations` counts a returning relayout once**: with `hide`, a relayout that won and came back after a later one lost had its iterations added twice, so the count jumped by thousands in one `step(1)`.
- **Hiding no type keeps the whole budget**: Rust `Hide::Types { node: None, edge: None }` split a numeric budget as if relayouts followed; the run now spends all of it, as with `Hide::None`. The bindings already mapped an empty `hide` to none.
- **A run done at create expects no iterations**: on `classic` and `multilevel`, a graph of under two nodes or without edges reports `expected_iterations` 0 (WASM `expectedIterations`) instead of its plan.
- **`DialOutOfRange` reports the dial as passed**: `detail.value` for a dial of 1.9 reads 1.9 in WASM and Python, not 1.899999976158142.
- **Python refuses bad pairs and names with the usual codes**: an item of `edges`, `captions` or `start` that is not a pair (such as `0`) or holds a value it can't take (`(0, -1)`, `(0, "x")`) raises `ValueError` with `InvalidOption` instead of `TypeError` or `OverflowError`, and an unknown `start` name raises `UnknownName` with the name in `detail`.
- **The networkx and igraph adapters pass `edge_weights=` and `edge_types=` on**: they failed with a `TypeError` before; given together with `weight=` or `edge_type=` they are refused with `InvalidOption`, as is a missing `size` or `weight` attribute.
- **`runLayout` reads `resumeFrom: null` as no resume**: before, `null` dropped the caller's `previous` and `pinned` (and `place: "new"` was refused). A `sliceMs` that is not a finite number now rejects with `InvalidOption`.
- **`kosmeo_energy::create_with` refuses unsafe `focus` and `grouped` settings**: a group region that is not a finite number above 0, or a gap below 0 or not finite, is refused with `OptionOutOfRange` (it blew the energy up during the run), and graphs over 999 nodes are refused with `TooLarge` when focus or group settings are set on another preset.
- **`isKosmeoError` requires a `detail` object**: an error-like object without one is no longer taken for a `KosmeoError`.
- **A refused `frame` names the side that fails**: a `frameWidth` of `NaN` or an infinite `frameHeight` reported the other side's value.
- **An unknown `tuning` key is named**: the error's message and `detail.key` (Python `detail["option"]`) name it, where it gave only the value.
- **Captions keep built `focus` and `grouped` apart**: from 1,000 nodes the rings and the groups are spaced by each node's box, caption included, so a caption no longer overlaps its neighbour or the next group (`focus` at 1,200 nodes with captions 80 wide: 213 overlaps to 0); layouts without captions are unchanged.
- **Built `grouped` checks its region and gap**: from 1,000 nodes and in 3D, a region or gap off its range is `OptionOutOfRange`, as below 1,000.
- **The result's tail pull stays within `resultBudget`**: it is paid from the projection's share instead of a budget of its own, in 2D and 3D, and its check count no longer wraps on wasm32 for a hub of high degree.
- **`hide: "auto"` in 3D with a given start chooses in 2D**: the start's x and y seed the 2D layout the choice is made on; it fell back to the front view.
- **`kosmeo_core::grid3::Grid3` has no `Default`**: the derived one panicked on first use; use `Grid3::new`.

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
