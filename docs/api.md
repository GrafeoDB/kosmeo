# API

The facade crate `kosmeo` re-exports the core types from `kosmeo-core` and adds the two entry points.

## Entry points

```rust
pub fn layout(input: &GraphInput, options: &LayoutOptions) -> Result<LayoutResult>
```

Checks the input and options, runs the layout to completion in steps of 1,000 and returns the result.

```rust
pub fn create_layout(input: &GraphInput, options: &LayoutOptions) -> Result<Box<dyn Engine>>
```

Starts a layout and hands back the engine, so the caller drives `step(n)` itself, for animated layouts and caller-side time caps. No engine reads a clock. Every refusal comes from `create_layout`: once a layout starts, `step` and `result` don't fail. A graph of 0 or 1 node, or without edges on the energy and force engines, is placed here, done before its first step (a single node at the origin).

`Engine::to_end()` steps a layout to its end, as `layout` does, to the same result as stepping it yourself. In Rust and Python the parts of a layout that don't need each other then run on several threads: the groups of the built `grouped` and `islands`, the runs of `restarts`, and the repulsion of `classic` from 2,000 nodes (that one also while stepping). A process uses at most 8 threads for all its layouts together, and their number never changes a layout. Python's `on_progress` steps the layout, so it doesn't share out groups and runs. The WebAssembly build uses one thread.

## Progress

`step(n)` returns a `Step` with `done` and `fraction`; `progress()` gives a `Progress` at any time:

| Field | Meaning |
| --- | --- |
| `fraction` | From 0 to 1, never falling, exactly 1 once done: work units done over units planned (see the budget below), so it moves evenly with the work, never with time. A run that converges before its plan jumps to 1 |
| `iterations` | Iterations run so far |
| `expected_iterations` | The iterations of the plan, when the engine knows it (`None` in the 2.5D mode, whose later runs depend on its choice) |
| `level`, `levels` | The force engine's current level, counted from the coarsest (0), and its level count; 0 and 1 elsewhere |

## Work budget

`LayoutOptions::budget` caps the work of a run in units that are the same on every machine, never a time: `WorkBudget::Auto` (the default) or `WorkBudget::Units(n)`, n above 0 (0 is `OptionOutOfRange`). WASM takes `budget: "auto" | number` and Python `budget="auto" | int`; a number that isn't a positive whole number is `OptionOutOfRange`, another type `InvalidOption`.

| Engine | A unit | `auto` | A number |
| --- | --- | --- | --- |
| Force (`classic`, `multilevel`, 2D and 3D) | One force evaluation: each Barnes-Hut node-body pair, plus one per node and one per edge, each iteration | `AUTO_UNITS`, 92,000,000: what 9,001 nodes at 4 edges per node spend, so a run that fits keeps the layout it had without a budget and larger graphs stop at it | Checked between iterations: a run may pass it by the one iteration that crossed it |
| Energy (`kosmeo`, `springs`, `focus`, `grouped`) | One annealing move | The schedule as set (`steps_per_node`), of which `focus` makes a quarter and `springs` half in 2D from 50 to 999 nodes, up to a cap on its work (below) | The schedule shortened to the most moves per node that fit; below one move per node, the run stops at it. Built `grouped` (3D, and 2D from 1,000 nodes) shares it between its `classic` runs; built `focus` is placed at create and spends none |
| `stress` | One pair moved towards its hop distance | 30 rounds over every pair (from `exactBelow` nodes the edges and the pivot pairs) | As many whole rounds as fit; below one round, the run stops at the budget |
| Layered (`tree`, `layered`, `radial`, `balloon`, `circle`) | None: placed at create | Accepted | `Unsupported` |

The force engine plans the budget across its levels, coarse levels first and few iterations on the finest, again at each level's start from the units actually spent, so a cut run is the best layout for that work rather than a converged run stopped halfway. Graphs that converge sooner stop sooner. Small graphs run 4 candidates; each gets an equal share of what is left when it starts. In the 2.5D mode the budget is the whole call's: the visible part gets the units in proportion to its share of the nodes plus edges, and the `classic` pass that lays the hidden types underneath gets the rest. `max_iterations` stays a hard cap per level; whichever limit comes first applies. For the behaviour before the budget, pass a large number.

**Fewer moves for `focus` and `springs`.** In 2D from 50 to 999 nodes, under `budget: "auto"` and unless `detail` is `"full"`, `focus` makes a quarter of its schedule and `springs` half: `focus` then takes about a third of the time and `springs` about half, for a few more crossings. The whole schedule is 1,300 moves per node by default: `steps_per_node` (1,000) and 30 % of it for the phase before. `detail: "full"` keeps the whole schedule, up to the cap below; a number budget starts from it too and shortens it only to fit the number.

**The cap on the energy presets.** An annealing move compares its edges and its node with whatever is near, and on `springs` with every node, so the same number of moves can take seconds on one graph and hours on another. Under `"auto"` a run therefore also has a cap on the work its moves do: the entries of its grids they look at (in 3D the cubes too) and the pairs of nodes they compare, the setup included. It is a count, never a time, so the same input ends at the same move on every machine. The cap is 4,000,000,000 of these for `kosmeo`, `springs`, `grouped` and `stress` (where it anneals) and 8,000,000,000 for `focus`, in 2D and 3D. A run within it keeps its schedule move for move. A run that would pass it skips moves and cools by its work instead, so it reaches the end of its schedule as the cap runs out: `units` is then below `planned`, and `cut` is true with `auto` still true. `kosmeo` runs whole up to 999 nodes at 4 edges per node; `springs` is cut from about 800 nodes at 3 edges per node, and dense graphs (19 edges per node) are cut on `kosmeo` and `grouped` from about 250 nodes, later on `focus` and `springs`, which make fewer moves. `chosen.crossingWork` (Python `chosen["crossing_work"]`, Rust `Chosen::crossing_work`) gives the work a move did on average, in the same units; it is absent on `stress`, in 3D and under a number. The cap doesn't apply to a number budget, which runs the moves it gives: `budget` set to the full schedule's moves gives the uncut run, however long it takes.

`result().chosen.budget` reports `BudgetUse { units, planned, auto, cut }`: the units spent (exact), the units planned, whether the budget was `auto`, and whether the budget, not convergence, ended the run; `None` on the layered presets. The 2.5D mode sums its runs. `Engine::budget()` gives the same at any time. The WASM result has `chosen.budget` as `{ units, planned, auto, cut } | null`, Python `chosen["budget"]` as a dict or `None`.

The layered presets and `circle` are placed at create, so their fraction is 1 from the start. The chunks you step in never change the final result, on every preset. The positions in between may differ: on the energy engine `step(1)` n times is `step(n)`, but on `classic` and `multilevel` a call runs whole iterations (at least one), and with `hide` a call ends where one of its runs finishes. Pin hashes on the final result, not on a frame mid-run. On `classic` and `multilevel`, a frame on a coarse level shows each node at its coarse node's spot, at the scale where the input edges have a mean length of `edgeLength` and centred as the finest level's frames, so a level change keeps the drawing's scale and centre; nodes merged on that level share a spot until it ends.

## Errors

`LayoutError::code()` gives the variant's name as a stable code, and `fields()` its values by name. The bindings hand both over: WASM throws an `Error` named `"KosmeoError"` with `code` and `detail` (camelCase keys, such as `{ layout, limit, nodeCount }` for `TooLarge`), and `isKosmeoError(e)` tells it from other errors; Python raises `ValueError` or `NotImplementedError` with `code` and `detail` attributes (snake_case keys). An option of the wrong shape or type has the code `InvalidOption` and `{ option }`.

| Code | When |
| --- | --- |
| `EdgeOutOfRange` | An edge names a node past the node count |
| `LengthMismatch` | A per-node or per-edge array has the wrong length |
| `DialOutOfRange` | A dial is outside 0 to 1 |
| `OptionOutOfRange` | A numeric option is outside its range, including a `main_node` past the last node |
| `Unsupported` | An option the preset's engine doesn't honour yet |
| `TooLarge` | More nodes than the preset's engine takes: focus or group settings on another preset in 2D from 1,000 (Rust `create_with`), `springs` with `detail: "full"` from the lower of `exactBelow` and 5,000, a run the energy engine anneals past 20,000 (`stress` with another term's weight set and every preset under `detail: "full"` included); `stress`, `focus`, `grouped`, `orbit` and `islands` past 1,000,000; every other layout past 3,000,000 in the browser and Node, where 4 GiB is all the memory WebAssembly can address, and past 100,000,000 in Rust and Python (`NODE_LIMIT`). A graph below it can still need more memory than there is, mostly for its edges |
| `NotImplemented` | A layout not built yet |
| `EngineNotEnabled` | The preset's engine is compiled out |
| `NoPrevious` | A pinned or anchor node without a `previous` position |
| `UnknownName`, `UnknownPreset`, `UnknownTerm` | A name nobody knows |
| `InvalidOption` | Bindings only: an option of the wrong shape or type |

### Live drag

`drag(node, x, y)` holds a node at `x`, `y` in the coordinates being drawn (`positions()` before done, `result()` after) and lets the graph follow. Every later frame and the result show the node exactly there, and it stays pinned there: `release(node)` ends the drag and keeps the pin, and `release(node, true)` frees it (a pin from `pinned` too). A node neither dragged nor pinned is left as it is.

- **While the layout runs**, the node is held from the next iteration (on a coarse level, the node there that holds it), and the rest of the run goes on as planned.
- **After done**, a drag or an unpin reopens a short relax around the node. The nodes up to 3 hops away move (each hop a third less), in whole rings while they number at most 1,000; every other node stays exactly where it was drawn, in `positions()` and `result()`. `step` returns not done until the relax settles: at most 100 iterations per `drag` or unpin call, fewer once the moves die down. `progress().fraction` stays 1, and the units count into `chosen.budget`.

Only `classic` in 2D drags, an energy preset drawn by it from `exactBelow` included, with or without `hide`. With `hide`, a drag before done draws the node at the pointer and waits: at done it reopens the relax as a drag after done would. A hidden node stays where it is dragged, and no forces move it. `chosen.drag` (and `Layout.canDrag`, at create) says so; elsewhere `drag` and `release` throw `Unsupported`. A node past the last is `OptionOutOfRange` (`node`), and a coordinate that isn't finite is `OptionOutOfRange` (`drag`). The same calls (create, every `drag`, `release` and `step(n)`, `n` included) give the same bytes.

## Core types

| Type | Role |
| --- | --- |
| `GraphInput` | The graph: `GraphInput::new(node_count, edges)` with edges as `[[from, to], ...]` index pairs |
| `LayoutOptions` | `LayoutOptions::preset(Preset)` or `LayoutOptions::default()`; fields for seed, dimensions, compactness, frame, start, dials and more |
| `Preset` | The 12 presets: `Kosmeo`, `Classic`, `Multilevel`, `Springs`, `Stress`, `Focus`, `Grouped` (annealed below 1,000 nodes, built from there under `detail: "auto"` and `"fast"`), `Layered`, `Tree`, `Radial`, `Balloon`, `Circle`; more looks are [recipes](https://github.com/GrafeoDB/kosmeo/tree/main/recipes) |
| `Engine` | The steppable layout: `step(n) -> Step`, `positions() -> &[f32]`, `result() -> LayoutResult`, `progress() -> Progress`, `budget() -> Option<BudgetUse>`, `finish()` (ends a run early; see below), `drag(node, x, y)` and `release(node, unpin)` (a live drag; see [Live drag](#live-drag)) |
| `LayoutResult` | `positions` (a pair per node in 2D), `drawn_as`, `drawn_reason`, `chosen` (engine and routing, `place`, and what the layout chose on its own: the focus node and rings of `focus`, the group source and count of `grouped`, the work against the `budget`, `classic`'s `gravity`), `group_bounds` (`grouped`: a box per group), `group` (`grouped`: each node's group, the index of its box), and the `measures` |
| `LayoutError` | See [Errors](#errors) |

**Coordinates.** Positions use mathematical axes on every preset and binding: x grows right, y grows up, as in sigma's graph space. A tree `"down"` has its root at the largest y, and `"right"` grows towards larger x. A renderer whose y grows down (canvas, SVG, most 2D APIs) draws each node at `(x, -y)`. Positions are in layout units, about `edgeLength` per edge, centred near the origin. A `frame` changes neither: it turns and stretches the layout to suit the frame's shape, and the caller still fits the result to the view.

### Measures

`result()` measures the layout it returns; `measures: false` skips that and leaves the ones below at 0. Rust has them in `LayoutResult::measures`, Python in the dict `measures`, JS as properties of the result. Three for comparing layouts:

| Rust | Python | JS | What it says |
| --- | --- | --- | --- |
| `crossings` | `crossings` | `crossings` | 2D: pairs of edges that cross. An estimate from a part of the edge pairs once the result budget runs out, as it does from 20,000 nodes on graphs with several edges per node: `partial` is then true. At most 4,294,967,295 |
| `angular_resolution` | `angular_resolution` | `angularResolution` | 2D: the smallest angle between two edges of a node, divided by the even share of its degree (360 degrees over its neighbours), as the mean over the nodes with two neighbours or more. From 0 (edges on top of each other) to 1 (every node's edges spread evenly, or no such node). 0 in 3D, where it isn't measured |
| `spread` | `spread` | `spread` | 2D and 3D: how uneven the edge lengths are, their standard deviation over their mean; 0 when all are equally long |

Overlapping nodes are `node_overlaps` in Rust and `clash` in Python and JS: those found so far where `partial` is true. `stress` (Rust and Python) compares every pair of nodes below `exactBelow` nodes and the edges plus the pivot pairs from there up.

## Options worth knowing

- **`engine`**: `"energy"`, `"force"` or `"layered"`, given instead of a preset: the engine with its neutral settings (`kosmeo`, `classic`, `layered`), to set its dials from there. With a preset it must be that preset's engine, else `InvalidOption`; an unknown name is `UnknownName`. Rust: `LayoutOptions::preset(EngineKind::Multilevel.neutral())`.
- **`preset`**: the named preset; the default is `kosmeo`.
- **`seed`**: deterministic, the same input and seed give the same positions.
- **`detail`**: `"auto"` (the default), `"fast"` or `"full"`. `"full"` keeps the exact engine at every size, up to 20,000 nodes, and the whole schedule of `focus` and `springs`, up to the [cap on their work](#work-budget); `springs` then refuses with `TooLarge` from the lower of `exactBelow` and 5,000 nodes. `"auto"` switches engine or method by the graph's size: `kosmeo`'s coarse path above the lower of `tuning.coarseTarget` and `exactBelow`, `springs` drawn as `classic` from the lower of `exactBelow` and 5,000 nodes, and `focus` and `grouped` built from 1,000 nodes. `"fast"` builds `focus` and `grouped` from 1,000 nodes too, and draws the energy presets as `classic` from their size (`kosmeo` above `tuning.coarseTarget`). The energy presets' cap on work follows `budget: "auto"`, not `detail`. `drawnReason` names every switch.
- **`device`**: `"auto"` (the default), `"cpu"` or `"gpu"`: where `runLayout` and kosmeo-view run a layout. It never changes the result: the GPU gives the CPU's bytes, and a GPU that doesn't is not used. See [GPU](#gpu).
- **`dimensions`**: `Two` or `Three`, on every preset (each 3D form in [presets](presets.md#3d)); a 3D preset name is the 2D preset with `dimensions: 3`.
- **`hide`** (2.5D): `"auto"`, or `{ node, edge }` with node types, edge types or both by name (`types`), each one name or a list of names (`{ node: ["City", "Place"], edge: "KNOWS" }`). The graph is laid out without those types, then `classic` places them underneath in one pass, on `layer` -1 at `opacity` 0.25; a hidden part that touches the rest at few nodes (fewer than half of its own) is laid out on its own and centred behind the graph. A name in a list twice is hidden once, an empty list hides nothing, and a name that isn't in `types` or that no node or edge carries is refused. `hiddenTypes` lists every hidden type, the node types first, each in the order given; `hidden` is the first of them. In Rust, `Hide::Types` takes one node type, one edge type or both, and `Hide::Several` lists of either. `"auto"` picks the one type that takes out the most nodes plus edges, by default at most half of either (`mostHiddenNodes`, `mostHiddenEdges`). `kosmeo`, `classic`, `multilevel`, `stress` and `springs` take it; the presets that place by structure (`grouped`, `radial`, `focus`, `tree`, `balloon`, `layered`, `circle`) refuse it with `Unsupported`. A numeric `budget` is split between the two passes.
- **`frame`** (WASM `frameWidth` and `frameHeight`): turns the layout's main axis onto the frame's long side and stretches it at most 1.09 towards the frame's aspect, so layouts fit the view as drawn. Without edges, the nodes and their captions are also pushed apart as drawn where the frame has the room; `project: false` or a `pushCap` of 0 leaves them.
- **`clear_overlaps`** (WASM `clearOverlaps`): unset by default, as `false`, which reports the node overlaps left in `measures` and `missed`, except on `kosmeo`'s coarse path (`detail: "auto"` above `tuning.coarseTarget` nodes), which clears them. `true` clears them on every preset, whatever the node sizes, in 2D (circles and captions) and 3D (spheres); a layout without overlaps keeps its bytes. The layout grows, past `compactness` where it must, and the energy and force presets then push apart the boxes that still meet. `layered` and `tree` only grow, across and down apart, and the other structured layouts only grow evenly, so rows, rings and crossings stay. Pinned and kept nodes stay put: nothing grows around them and only the other nodes move. With a `frame`, the energy and force presets only push, on the drawn sizes, as far as it takes or up to `pushCap` radii when that is set: a frame with too little room for its nodes keeps some overlaps and gains crossings. The work counts towards `resultBudget`; a run that uses it up reports what is left. In Rust a `Switch`, where `Auto` (the default) is unset. See [presets](presets.md#overlaps).
- **`start`**: the energy presets' start, by name in JS and Python: `"preset"` (the default, the preset's own), `"auto"` (`kosmeo`'s own: the start and annealing area by the graph's size, see [presets](presets.md)), `"spectral"`, `"planar"` or `"pivot"` (Pivot MDS refined by stress SGD); Rust and Python also take positions (`Start::Given`). A chosen start stays at every size, where a preset's own gives way to the pivot start from the lower of `exact_below` and 5,000 nodes up (`"auto"` keeps its pick). `chosen.start` reports `{ name, area, reason }` on the energy presets, `reason` `null` unless the start was `"auto"`. It is to read, not to pin: `"auto"` also picks the area mode and whether moves may add crossings, which no `start` value pins (`tuning.autoBand` only moves the size where it switches), so `start: "planar"` doesn't reproduce an `"auto"` run that chose the planar start; `"auto"` itself gives the same bytes every time.
- **`previous`, `pinned`, `anchor`, `moveKind`**: a warm start for `classic` and 2D `multilevel`: pinned nodes keep their exact positions, new nodes start in rings around the anchor or beside their placed neighbours. 2D `multilevel` takes `previous` only with `pinned` (every value `false` pins nothing), and so does `stress` in 2D and 3D, without `anchor` or the move cap: the run starts from `previous` in the caller's coordinates, new nodes placed as `classic` places them, pinned nodes keep their positions bit for bit, and nothing grows or centres the layout. `stress` takes them only with its own term weights; with another term's weight it refuses them with `Unsupported`, as `kosmeo`, `springs` and the other presets do. 3D `multilevel` takes `previous` with or without `pinned`, without `anchor` or the move cap.
- **`layering`** (`layered` and `stack`): `"auto"` (the default), `"longest-path"` or `"breadth"`. The longest path keeps every edge pointing down, after reversing the edges that close cycles; breadth puts each node at its hops from its component's root, so every edge stays within a layer or goes to the next. `"auto"` takes breadth when more than a tenth of the edges close cycles (the input carries no real direction), else the longest path; `chosen.layering` reports the one used. Past 20 virtual nodes per node (long edges split per layer), the ordering leaves long edges out and draws them straight. Rust `LayoutOptions::layering`, Python `layering=`.
- **`place`**: `"all"` (the default) or `"new"`, incremental placement with `previous`: every node that has a previous position stays exactly where it was (bit for bit, in every frame and in `result()`, with `frame` and `pushCap` too), and only the new nodes are placed. They are seeded around the anchor or beside their placed neighbours and relax with `classic`'s forces on the whole graph without coarsening, at most 100 iterations (fewer when they settle, and fewer under a numeric `budget`). Until the relax is done, `positions()` shows each new node at its origin (the anchor, else its first kept neighbour, else its seed); the last frame and `result()` show the relaxed places, so a caller tweens the new nodes out from the origin while nothing else moves. Each new node is placed within 2 L of its origin (L the edge length), then moved apart from overlapping nodes, which can carry it further. Overlaps are cleared as far as the separation can within its pass limit, and the remaining count is reported in `measures` (`clash`, Rust `node_overlaps`). It works whatever layout drew the kept positions: a caller such as grafeo-ui calls `classic` with `place: "new"` after a `tree`, `circle` or any other layout, since the previous positions are only coordinates. `pinned` and `moveKind` change nothing with it. Refused with `Unsupported` on a preset not drawn as `classic` in 2D (in 3D, on `multilevel`, the layered presets, and the energy presets below `exactBelow`); with `OptionOutOfRange` (option `place`) without a `previous` position for any node; an unknown value is `UnknownName`. `chosen.place` (Python `chosen["place"]`) reports it. With `hide`, hidden nodes that have a previous position stay exactly there too, and new hidden nodes are placed at their visible neighbours' centre when the relax is done; `drawnReason` is `"hide: new nodes placed, the others kept (place: new)"`. `hide: { node, edge }` keeps the caller's hidden types, unscored (`score` 0, as on a cold run); with hide `"auto"` and no types, an expansion may change the hidden type; pass the previous `hiddenTypes` to keep it.
- **`main_node`** (WASM `mainNode`): the middle of `focus`, the root of the tree layouts; the top node by PageRank when unset.
- **`edge_lengths`** (Rust `GraphInput::edge_lengths`, WASM `edgeLengths`): per edge, the length to draw it at beside the others, finite, above 0 and the longest at most 1,000 times the shortest (else `OptionOutOfRange`); a wrong count is `LengthMismatch`. Only the ratios count: lengths are taken relative to their mean, which stands for `edgeLength`, so equal lengths are the layout without them. Parallel and reversed edges take the mean of theirs, and a self-loop's length is ignored. On `stress`, `kosmeo` and `springs`, in 2D and 3D, an edge aims for its own length and every other pair for the length of the shortest path between them, which the `stress` measure then counts too. `stress` follows the lengths closest; on `kosmeo` and `springs` they're weighed against the other goals, and `dials.length` raises them. Lengths that contradict each other (an edge longer than the path around it) are met halfway. Without a `frame`, the finished layout grows until nine in ten edges, drawn at their own length, clear the nodes at their ends, so lengths far apart make a large drawing; the edges too short for that are drawn as short as their nodes' sizes allow. `kosmeo` keeps its exact engine with them, equal lengths too, up to that engine's 20,000 nodes, since the coarse path's forces have no lengths, and `drawn_reason` says so; on large graphs `stress` is faster, and takes up to 1,000,000 nodes. The other presets, and `springs`, `stress` and `kosmeo` where they're drawn as `classic`, refuse them with `Unsupported` (option `edge_lengths`). With `hide`, the visible part follows them. With lengths a layout runs on the CPU (`deviceReason` `"unsupported"`).
- **`ring_weight`, `group_weight`** (WASM `ringWeight`, `groupWeight`): the weights of the terms that hold `focus`'s nodes on their ring (50,000) and `grouped`'s groups in their region (10,000,000), per node.

## Goals across engines

The goals a caller sets (a term's dial or weight, `compactness`, or `shape`) are inputs on the energy engine. Elsewhere a layout may meet a goal by construction, whatever the value, or not apply it; where it applies one, it reads the dial, not a raw weight. `result().chosen.goals` lists the goals the run's options set, by what the layout that drew it did with them: `{ honoured, fixed, ignored }`, each an array of goal names (Python `chosen["goals"]`, a dict of lists; Rust `Chosen::goals`). The lists are empty when no goal was set. A goal switched off (its weight 0, else its dial 0) counts as honoured everywhere. An energy preset drawn as `classic` (`springs` from `exactBelow` nodes, or with `detail: "fast"`) reports `classic`'s column, so a `cross` dial set there shows as ignored.

`presetDials(name, dimensions?)` (Python `kosmeo.preset_dials(name, dimensions=2)`, Rust `kosmeo::preset_dials(preset, dimensions)`) lists a preset's goals, every term and then `compactness`: `{ goal, value, status }`, with `value` the preset's own weight or compactness (weights `null` off the energy presets) and `status` `"honoured"`, `"fixed"` or `"ignored"`. A 3D name implies `dimensions` 3. A preset that refuses the dimensions throws `Unsupported`, and an unknown name throws `UnknownPreset`.

What each layout does with each goal, from `presetDials` (honoured: applied as an input; fixed: met by construction, the value changes nothing; -: ignored). A `fixed` that a measure can check (overlaps, nodes on edges, edges through captions, crossings) is checked by a test on random graphs and random trees. The table is for any graph; on a forest, `tree`, `radial` and `balloon` guarantee no crossings, and `tree` no edge through a caption, which `chosen.goals` reports as fixed.

`compactness` has one scale on every engine: 1 is the tightest the layout allows, 0 the loosest. The energy engine sets its area target from it (3.6 times larger at 0 than at 1), the force engine its room cap, the layered engine its L (from the largest node plus the edge gap at 1 to three times that at 0). Unset, a force layout sits at about 0.05 and a layered one at about 0.38 for nodes without a size, the `value` `presetDials` gives. On `layered`, the `cross` dial sets how long the crossing sweeps run: higher lowers crossings on most graphs, not on every one.

| Goal | `classic`, `multilevel` | `kosmeo`, `stress`, `springs`, `focus`, `grouped` | `layered` | `tree` | `radial`, `balloon` | `circle` | `classic 3D`, `multilevel 3D` | `kosmeo 3D`, `stress 3D`, `springs 3D` | `orbit` | `stack`, `ball` | `cone`, `onion`, `bubble` | `islands` |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `stress` | - | honoured | - | - | - | - | - | honoured | - | - | - | - |
| `node` | fixed | honoured | fixed | fixed | fixed | fixed | fixed | honoured | fixed | fixed | fixed | fixed |
| `node_edge` | fixed | honoured | - | - | - | - | - | honoured | - | - | - | - |
| `edge_edge` | - | honoured | - | - | - | - | - | honoured | - | - | - | - |
| `label` | - | honoured | - | - | - | - | - | - | - | - | - | - |
| `cross` | - | honoured | honoured | - | - | - | - | - | - | - | - | - |
| `cross_angle` | - | honoured | - | - | fixed | - | - | - | - | - | - | - |
| `angle` | - | honoured | - | - | fixed | - | - | - | - | - | - | - |
| `fan` | - | honoured | - | - | fixed | - | - | - | - | - | - | - |
| `length` | fixed | honoured | fixed | fixed | fixed | - | fixed | honoured | fixed | fixed | fixed | fixed |
| `sibling` | - | honoured | - | fixed | fixed | - | - | honoured | - | - | fixed | - |
| `centre` | - | honoured | - | fixed | fixed | - | - | honoured | fixed | - | - | - |
| `shape` | - | honoured | - | - | - | - | - | honoured | - | - | - | - |
| `stability` | - | honoured | - | - | - | - | - | - | - | - | - | - |
| `depth` | - | - | - | - | - | - | - | - | - | - | - | - |
| `anchor` | - | - | - | - | - | - | - | - | - | - | - | - |
| `repel` | fixed | honoured | - | - | - | - | fixed | honoured | - | - | - | - |
| `compactness` | honoured | honoured | honoured | honoured | honoured | honoured | honoured | honoured | - | honoured | honoured | - |

## Force options (`classic`)

`classic` is the classic force-directed look, with the settings grafeo-ui's layout infers; these options set what that layout lets a caller set. In Rust they are fields of `LayoutOptions`. They apply wherever `classic` draws: in 2D and 3D, with `previous`, `place: "new"` and `hide`, and for the energy presets drawn as `classic` (`springs` from `exactBelow` nodes, or with `detail: "fast"`). The other presets ignore them, except the edge weights, which they refuse.

| Rust (WASM, Python) | Default | Meaning |
| --- | --- | --- |
| `GraphInput::edge_weights` (`edgeWeights`, `edge_weights=`) | none: every edge 1 | Per edge, its weight, finite and at least 0: attraction is scaled by `weight^edgeWeightPower` and each node's mass is 1 plus its weighted degree. Parallel and reversed edges are drawn as one with the mean of their weights; on coarse levels an edge weighs the mean of the input edges it stands for, so all weights 1 is the unweighted layout. In 2D, keep the largest weight within about a million times the smallest positive one, and the same for `weight^edgeWeightPower`: past that, the lightest nodes may crowd together. Refused with `Unsupported` (option `edge_weights`) on a preset not drawn as `classic`, until the energy engine takes weights. Python names it `edge_weights` because its `term_weights=` are the energy terms' weights; the networkx and igraph adapters take `weight="attr"`, an edge attribute every edge must have |
| `edge_weight_power` (`edgeWeightPower`, `edge_weight_power=`) | 1 | The power of the weights in the attraction, finite, at least 0; 0 leaves the attraction unweighted (the masses still count the weights) |
| `hubs` | `"neutral"` | `"neutral"`: plain attraction. `"outside"`: hubs pushed outward, the attraction at a node times the mean mass over its mass. `"centre"`: hubs drawn in, the attraction times the node's mass over the mean mass. Another name is `UnknownName` |
| `cluster_separation` (`clusterSeparation`, `cluster_separation=`) | 0 | 0 to 1: a blend from linear attraction towards logarithmic attraction, `ln(1 + d)`, which separates clusters |
| `gravity`, `None` for auto | `"auto"` (0.05 in 2D, 0.2 in 3D) | The pull towards the centre, `"auto"` or a finite number at least 0; in 3D the auto value is 0.2 so `classic` holds a round form, on `kosmeo`'s coarse path it is 0.01 in 2D and 0.04 in 3D, and an explicit value wins (WASM: another type is `InvalidOption`). `chosen.gravity` reports `{ value, auto }` on `classic` and `kosmeo`'s coarse path (Python `chosen["gravity"]`, Rust `Chosen::gravity`), `null` on the other presets |
| `gravity_grows` (`gravityGrows`, `gravity_grows=`) | `true` | Gravity growing with the distance from the centre; `false` pulls with the same force at any distance |
| `pack` (`pack`, `pack=`) | 1 | The smaller components and isolated nodes packed in near the main body, this many edge lengths outside its circle, finite, at least 0; `null` (Python and Rust `None`) leaves them where gravity holds them |
| `theta` | 0.9 | The Barnes-Hut accuracy, finite, at least 0, 0 summing every pair: a cell counts as one body for a leaf's nodes when its side over its distance to the leaf's box is below it; it is rounded to a 256th. `multilevel` keeps its own, 0.7 |

Out of range is `OptionOutOfRange` with the Rust name (`weight`, `edge_weight_power`, `cluster_separation`, `gravity`, `pack`, `theta`).

## Tuning

`tuning` sets the engine constants that shape the output, one object of key names to numbers (`{ dragHops: 2 }` in JS, `{"drag_hops": 2}` in Python, the `Tuning` struct in Rust); a key left out keeps its default. A key not in the table, or a value outside its range, is `OptionOutOfRange` (option `tuning` for the key, else the key's name). `chosen.tuning` reports the keys set away from their default, and is absent when none is, so a run at the defaults gives the same bytes as before.

| Key (JS / Python) | Default | Range | What it sets |
|---|---|---|---|
| `placeReach` / `place_reach` | 2 | 0 to 100 | `place: "new"`: how far a new node may end from its origin, in edge lengths |
| `dragHops` / `drag_hops` | 3 | whole, 1 to 10 | A drag after done: the hops around the dragged node that relax |
| `dragRegion` / `drag_region` | 1,000 | whole, 1 to 1,000,000 | A drag after done: the most nodes that relax, in whole rings past the first |
| `dragCap` / `drag_cap` | 100 | whole, 1 to 100,000 | A drag after done: the most iterations a drag or an unpin reopens |
| `pivots` / `pivots` | 50 | whole, 1 to 1,000 | The energy engine from `exactBelow` nodes: the pivots the stress pairs are measured from. `stress` without other goals takes more below 10,000 nodes: as many times this as the graph is smaller |
| `seedGap` / `seed_gap` | 2.5 | 0.01 to 100 | `place: "new"`: the gap between the rings new nodes are seeded on around a node, in its sizes |
| `firstRing` / `first_ring` | 4 | 0 to 100 | `place: "new"`: the first seed ring's radius, in the node's sizes |
| `beside` / `beside` | 0.5 | 0 to 100 | `place: "new"`: how far apart new nodes with no placed neighbour are seeded, in edge lengths |
| `shrink` / `shrink` | 0.75 | 0.1 to 0.99 | The force engine: coarsening stops at a level that keeps more than this share of the nodes |
| `roomStep` / `room_step` | 1.1 | 1.01 to 10 | The force engine: the factor the room grows by while its nodes overlap |
| `outlierShare` / `outlier_share` | 0.01 | 0 to 0.5 | The share of nodes that may lie beyond the circle a frame's fit is set by |
| `outlierMargin` / `outlier_margin` | 0.1 | 0 to 10 | How far past that circle, as a share of its radius, an outlier is pulled in to |
| `frameStretch` / `frame_stretch` | 1.09 | 1 to 10 | With a frame: the most a layout is stretched along an axis towards the frame's aspect |
| `areaRange` / `area_range` | 3.6 | 1 to 100 | The energy engine: the area at compactness 0 over the area at 1 |
| `floorPhase` / `floor_phase` | 0.3 | 0.01 to 1 | The energy engine: the floor phase's share of the moves |
| `onePhase` / `one_phase` | 0.6 | 0.01 to 1 | The energy engine: the moves of a run in one phase, as a share of the schedule |
| `floorStep` / `floor_step` | 1.1 | 1.01 to 10 | The energy engine: the factor the size floor grows by while nodes overlap |
| `startScale` / `start_scale` | 0.6 | 0.01 to 10 | The energy engine: the start drawn in about its centre by this factor before the run |
| `moveReach` / `move_reach` | 1.6 | 0 to 100 | The energy engine: a move's reach at the start, in the layout's units, falling to 0.07 at the end |
| `rounds` / `rounds` | 8 | whole, 1 to 1,000 | The energy engine: the rounds a phase checks its area in |
| `deltaNode` / `delta_node` | 0.4 | 0 to 10 | The energy engine: the clearance the node term keeps between node boxes, in edge lengths |
| `deltaNodeEdge` / `delta_node_edge` | 0.3 | 0 to 10 | The energy engine: the clearance between a node and an edge, in edge lengths |
| `deltaEdgeEdge` / `delta_edge_edge` | 0.15 | 0 to 10 | The energy engine: the clearance between two edges, in edge lengths |
| `deltaLabel` / `delta_label` | 0.12 | 0 to 10 | The energy engine: the clearance between a caption and an edge, in edge lengths |
| `exactCap` / `exact_cap` | 5,000 | whole, 1 to 20,000 | The energy engine: the most nodes `exactBelow` keeps every pair for |
| `autoBand` / `auto_band` | 50 | whole, 0 to 20,000 | `start: "auto"`: from this many nodes the energy engine starts from `classic`'s result |
| `ballWeight` / `ball_weight` | 1,000 | 0 to 1,000,000,000 | 3D energy layouts: the ball term's weight |
| `minAngle` / `min_angle` | 25 | 1 to 90 | The energy engine's `angle` term: the smallest angle between edges at a node, in degrees |
| `edgeClearance` / `edge_clearance` | 3 | 0 to 100 | How far an edge passes clear of a node's circle, in drawn units, measured and projected |
| `edgeEdgeGap` / `edge_edge_gap` | 4 | 0 to 100 | How close two edges may come before the measure counts them, in drawn units |
| `defaultRadius` / `default_radius` | 7 | 0.1 to 1,000 | The radius of a node without a size, in drawn units |
| `captionGap` / `caption_gap` | 9 | 0 to 1,000 | How far right of a node's centre its caption starts, in drawn units |
| `coarseTarget` / `coarse_target` | 300 | whole, 50 to 20,000 | `kosmeo` under `detail: "auto"`: above this many nodes, or above `exactBelow` when that is lower, the coarse path (see [presets](presets.md#sizes)); also where `detail: "fast"` draws `kosmeo` as `classic` |

`restarts` (the energy presets in 2D and 3D, 1 to 100, default 1) runs the layout from `seed`, `seed + 1` and so on, one after the other (side by side in Rust's `layout` and in Python), and keeps the run of lowest energy (the sum of every node's local energy where it ends; the first of equals). Frames show the run in progress, `progress().fraction` counts every run, and `chosen.restarts` reports `{ runs, kept }`, `kept` counted from 0 (absent for one run). Each run has the whole `budget` to itself, or under `"auto"` the whole cap, and `chosen.budget` reports their sum. The other layouts, an energy preset drawn by `classic`, `hide` and the built `focus` and `grouped` refuse more than 1 with `Unsupported`.

## WASM package

`new Layout(nodeCount, edges, options)` with an `Options` object (preset, seed, captions, size, edgeLength, compactness, motion, maxIterations, budget, resultBudget). `run.step(n)` returns done-ness, `run.progress()` `{ fraction, iterations, expectedIterations, level, levels }`, `run.positions()` the flat positions, `run.result()` the projected positions, crossings, overlaps, `angularResolution`, `spread`, `partial` ([measures](#measures)), missed goals and `group` (`grouped`: a `Uint32Array`, else `null`). `run.finish()` ends a run early, for a caller's own time limit: the run takes its last scale step and is done, `positions()` and `result()` give the finished, clean layout of the work done (no overlaps; from 50 nodes `kosmeo` returns its `classic` start instead when that crosses less), and `result().chosen.stopped` reports `{ early: true, fraction }` (`null` for a run that ran to its end; Rust `Engine::finish`, `Chosen::stopped`). kosmeo reads no clock: a run nobody stops gives the same bytes on every machine, a stopped one depends on when it was stopped. `run.engine` names the engine that runs it, as `result().chosen.engine` will (`"energy"`, `"force"` or `"layered"`; Rust `kosmeo::engine_of(options, node_count)`, or `kosmeo::engine_for(input, options)` for a graph with edge lengths). `backend()` reports `"wasm"` or `"js"` (`null` before `init()` resolves; the `wasm` and `asset` entries only `"wasm"`). `run.canDrag`, `run.drag(node, x, y)` and `run.release(node, unpin?)` drag a node live (see [Live drag](#live-drag)). An `Options` takes no other keys: setting an unknown one throws a `TypeError` in strict-mode code (every ES module), and the removed `weights` throws `InvalidOption` (renamed to `edgeWeights`).

### Runner

```ts
runLayout(nodeCount, edges, options, run?): Promise<LayoutResult>
```

Runs a layout without blocking the thread it is on: the main thread, a Worker or Node, one loop with no DOM use. The first three arguments are the `Layout` constructor's, with the same checks, and `device` decides where it runs ([GPU](#gpu)); `run` is `{ sliceMs = 6, onFrame, frameMs = 100, frames = true, signal, stop, resumeFrom, control }`. It resolves to what `result()` gives after a direct create, step to done; the caller owns that result and frees it, as with the direct API. `kosmeo`, `kosmeo/wasm`, `kosmeo/asset` and `kosmeo/js` export it, each bound to its own classes. The main entry's rejects until `init()` has resolved (there is no `Options` to pass before), and `kosmeo/wasm`'s and `kosmeo/asset`'s need `init()` like their classes.

| Option | Meaning |
| --- | --- |
| `sliceMs` | Milliseconds of work before yielding to the event loop, through `scheduler.yield`, else a `MessageChannel` message, else `setTimeout(0)`. The clock is read only between chunks, so the longest slice is `sliceMs` plus one chunk: one iteration on `classic`, one iteration or at most 2,048 nodes' forces of one on `multilevel`, one to 16 annealing moves on the energy presets (sized from the clock, one move once a chunk runs over `sliceMs`). A `classic` iteration grows with the graph; one `kosmeo` move near 1,000 nodes takes 10.6 ms in WASM |
| `onFrame` | Called with `{ positions, progress }`: `positions()` and `progress()` as the direct API gives them |
| `frameMs` | Frames come at least this many milliseconds apart, and always at a level change of the force engine |
| `frames` | `false`: no `onFrame` calls, the same slicing (for reduced motion) |
| `signal` | An `AbortSignal`: an abort stops the run at the next chunk and rejects with a `DOMException` named `"AbortError"`; an aborted signal rejects at once, creating no run |
| `stop` | An `AbortSignal`: an abort ends the run early at the next chunk (`run.finish()`) and resolves with the finished result of the work done, `chosen.stopped` set |
| `control` | An object the runner fills before the first chunk: `canDrag`, and `drag` and `release` on the live layout, which take effect at the next chunk. Once the run is freed (done, aborted or failed) they throw `InvalidState`; to drag a finished layout, drive a `Layout` of your own |
| `resumeFrom` | Positions, such as the last frame's, passed as `previous` with no pins (and the caller's `Options` left as it came): `classic` starts from them in the caller's coordinates, its mean move held to `moveKind`'s cap. The presets that take no `previous` without `pinned` refuse it with `Unsupported` |

A chunk is the engine's own unit: `step(1)`, one iteration on `classic`, and on `multilevel` one iteration or, on a level past 2,048 nodes, one part of it (the positions are the same to the bit); 16 annealing moves on the energy presets; the layered presets and `circle` are done at create and finish without a loop. A refusal at create rejects with the constructor's `KosmeoError` before any frame. The run is freed on done, abort and error, an error thrown by `onFrame` included.

The slicing never changes the final result: it is byte-identical to the direct run at every `sliceMs`. The frames in between differ with the chunking and the clock, as the positions between `step` calls do (see the budget above); pin hashes on the result, not on a frame.

### GPU

With WebGPU, `runLayout` hands whole levels of `classic` and `multilevel` to the GPU, in 2D and 3D, of the energy presets drawn as `classic`, and of `kosmeo`'s coarse path once its energy phase is done, and from `exactBelow` nodes the descent of `stress`, its finish staying on the CPU. All compute with integers, so the positions are the same to the byte wherever they run. `hide`, `previous` (so `resumeFrom` too), the energy engine's annealing, `restarts` and every other preset stay on the CPU.

| `device` | Where the run goes |
| --- | --- |
| `"auto"` | The GPU for levels of at least 3,000 nodes, the CPU for the rest. A run starts on the CPU and moves over at its next level, or between two steps of the descent, once the GPU is ready. A descent stays on the CPU where its steps are small, on graphs with large hubs. It opens in the background at the first run, and a GPU that was idle first needs a moment of work to reach full speed. Without a GPU, or with one too slow to gain anything (most integrated ones), the run stays on the CPU |
| `"cpu"` | The CPU |
| `"gpu"` | The GPU for levels of any size, waiting for it to open. Rejects with `Unsupported` (option `device`) when there is none or the layout doesn't run there |

Before its first level, a GPU lays out a small graph with a known result, and one that gets it wrong is treated as none. After a level the GPU can't finish (a lost device, a graph past its memory), that level and the rest of the run are the CPU's. A drag takes the run back to the CPU, which holds the node, and a run with `frame` whose graph is too small for coarser levels stays there.

`chosen.device` is `"gpu"` once a level ran there, else `"cpu"`, and `chosen.deviceReason` says why: `"asked"`, `"size"` (too few nodes), `"speed"`, `"unavailable"` (no GPU, or it failed) or `"unsupported"` (the layout doesn't run there). `"speed"` or `"asked"` with `"cpu"` means no level went there: the GPU was still opening, waking or compiling its kernels, or is too slow, a drag came first, or the run was one of those that stay on the CPU. In Rust and Python, and on a `Layout` stepped directly, every run is on the CPU, and `device: "gpu"` is refused with `Unsupported`.

A caller with a step loop of its own uses `gpuLevels` from `kosmeo/gpu`, on a `Layout` made without `device: "gpu"`:

```ts
import { gpuLevels } from "kosmeo/gpu";

// Throws `Unsupported` without a GPU
const gpu = await gpuLevels(run, nodeCount, "gpu");
// true: a level ran on the GPU, so ask for the next one before stepping
while ((await gpu.level()) || !run.step(1));
```

`level(next)` calls `next` after each slice of about 30 ms, with the run showing the level so far: return `"go"` to go on, `"hand back"` to continue on the CPU from there, or `"drop"` to give the level up. With `"auto"` the GPU opens and wakes while the run steps, so the loop has to yield to the event loop while `gpu.opening` is true, with a `MessageChannel` message: `scheduler.yield` goes first in line each time and keeps the GPU from opening.

### graphology

```ts
import { fromGraphology, assignPositions } from "kosmeo/graphology";

const input = fromGraphology(graph, { size: "size", weight: "weight", edgeType: "type" });
const options = new Options();
options.preset = "classic";
Object.assign(options, { size: input.size, edgeWeights: input.edgeWeights, edgeType: input.edgeType, types: input.types });
const result = await runLayout(input.nodeCount, input.edges, options);
assignPositions(graph, input.ids, result.positions); // sets x and y on every node
```

`kosmeo/graphology` is plain JavaScript with no dependency and no engine import, so it works beside every entry; it is the counterpart of Python's `kosmeo.networkx`. `fromGraphology(graph, attributes?)` takes any graphology graph (directed, undirected, mixed or multi) and returns `{ ids, nodeCount, edges, size?, edgeWeights?, edgeType?, types? }`: node ids in graphology's order (node `i` of the layout is `ids[i]`), edges as index pairs with self-loops and parallel edges kept, and for each attribute named, the arrays under the `Options` names they go to. `size` and `weight` name number attributes; `edgeType` names an attribute whose values become edge types, numbered in order of first appearance and named in `types`. Every node or edge must have a named attribute: the first without one, or with a number that isn't finite, throws a `KosmeoError` with code `InvalidOption` naming it, as the Python adapters do. `assignPositions(graph, ids, positions, { dimensions })` writes the engine's flat positions back as the node attributes `x`, `y` and, with `dimensions: 3`, `z`; positions of another length, or `dimensions` other than 2 or 3, throw a `RangeError`. Both are duck-typed: an object with `order`, `forEachNode` and `forEachEdge` (and `setNodeAttribute` to write) will do, and one without throws a `TypeError` naming what it lacks.

### Cytoscape.js

```ts
import cytoscape from "cytoscape";
import kosmeo, { type KosmeoLayoutOptions } from "kosmeo/cytoscape";

cytoscape.use(kosmeo);
const options: KosmeoLayoutOptions = { name: "kosmeo", preset: "classic", animate: true };
cy.layout(options).run();
```

`kosmeo/cytoscape` is a layout extension with no dependency. Cytoscape's own layout options (`fit`, `padding`, `animate`, `animationDuration`, `animationEasing`, `animateFilter`, `nodeDimensionsIncludeLabels`, `spacingFactor`, `transform`, `zoom`, `pan`, `ready`, `stop`) work as in its built-in layouts; every other option goes to the engine's `Options`, and an unknown one is refused. `engine` takes an entry module to run, such as `await import("kosmeo/layered")`; without it the extension imports `kosmeo`. Each node is laid out as the rectangle of its bounding box (its label's too with `nodeDimensionsIncludeLabels`), kept clear of the others. The layered presets (`layered`, `tree`, `radial`, `balloon`, `circle` and their 3D names), which place without caption boxes, keep a circle of half the diagonal clear instead; with mixed sizes `radial` (and, by about 1 px, `layered` and `tree` on graphs that aren't trees) can still overlap, unless `clearOverlaps` is `true`. Setting `size`, `captions` or `tuning.captionGap` hands those to the engine as given. The run is asynchronous: `layoutstart`, `layoutready` and `layoutstop` fire when the positions are applied, as with Cytoscape's discrete layouts. A refusal goes to the `error(e)` option (a `KosmeoError` for the engine's own), or surfaces as an unhandled rejection without one. Compound nodes' parents are not placed, as in Cytoscape's other layouts, and an edge to or from a parent is left out of the layout; 2D only. In TypeScript, annotate the options with `KosmeoLayoutOptions` and pass the variable, as above: it checks the preset and every option key, while Cytoscape's own types refuse the keys of an object literal that its built-in layouts don't have.

### React Flow

```ts
import { layoutReactFlow } from "kosmeo/reactflow";

setNodes(await layoutReactFlow(nodes, edges, { preset: "layered" }));
```

`kosmeo/reactflow` fills the slot React Flow's layouting guide gives Dagre and ELK, with no dependency and no React. `layoutReactFlow(nodes, edges, options?)` returns the nodes with `position` set to each one's top-left corner, everything else kept. A node's size is its `measured.width` and `measured.height`; a node not measured yet is a square of twice the default radius (`tuning.defaultRadius`, 7). Sizes, captions and `engine` work as in the Cytoscape extension. It rejects with the engine's `KosmeoError` when the engine refuses, and with a `RangeError` for an edge naming a node not in `nodes`; 2D only.

## Python package

`kosmeo.layout(node_count, edges, preset=..., seed=..., ...)` takes the same keyword arguments as the WASM options, for Python 3.13 to 3.15 (one abi3 wheel serves the whole range). `on_progress=fn` calls `fn(fraction)` after every batch of steps. Adapters: `kosmeo.networkx.layout(G)` and `kosmeo.igraph.layout(g)`.
