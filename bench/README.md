# Benchmarks

kosmeo's layouts against other libraries on equal terms: the same graphs, the same machine, every drawing scored by one program. A cell kosmeo doesn't win is reported as it is. The harness is not part of any published package, and the libraries it measures are dependencies of this folder only.

## Run it

```bash
cd bench
npm ci --ignore-scripts   # once, and again when package-lock.json changes
npm run bench             # everything, into results/
npm run trial             # a short run to see that it works, into out/trial/
npm test                  # the rules that decide a win
```

`npm run bench` builds the WebAssembly package, the native programs and the Python wheel from this checkout, writes the graphs, times every cell one at a time, scores the drawings and writes `results/results.json` and one table per family. Parts of a run: `-- --only force,stress`, `-- --env browser,native`, `-- --sizes 1000,5000`, `-- --no-build`. A run replaces the tables of the families it covers, and `results.json` whole.

It needs what building kosmeo needs (see [CONTRIBUTING.md](../CONTRIBUTING.md)), `uv`, Graphviz on `PATH`, and Playwright's Chromium (`npx playwright install chromium`). The native runs of `radial`, `balloon` and `circle` also need CMake and a C++20 compiler: they download OGDF and compile it, which takes long the first time. `s-gd2` has no wheel for every platform and may need a C++ compiler.

**For numbers that count, nothing else may run**: no builds, tests or browsers, no other benchmark, no indexing or virus scan, on mains power. The run reports how busy the processor was before and after, and warns above 10 %.

## Equal terms

- **Like against like**: WebAssembly against JavaScript and WebAssembly in the same page (`browser`) and in Node (`node`), native Rust against native C and Rust as whole processes (`native`), Python packages from a Python call (`python`). One thread each, kosmeo on the CPU: native and Python runs are held to one processor core (not on macOS, which has no way to do so), since kosmeo and others share work out over threads where they can.
- **The same graph**: no loops, no edge twice. The generated random graphs are cut to their largest component, so a library without a rule for loose parts isn't judged on how far they drift. Only `disconnected` keeps its parts, to judge exactly that.
- **The library's own defaults**, with what its documentation tells a user to set. Every setting is listed under its table.
- **Seeds**: each warm run has its own seed, where the library takes one; tables show the median.
- **Only the layout is timed**: a library's graph object is built before the clock starts and its positions are read after it stops. kosmeo's copy of the flat arrays is timed, and Graphviz's reading and writing of text, since neither can be taken apart. kosmeo's own quality measures are off, as no other library takes them.
- **Native programs** are timed from start to exit, less the same program's time on a graph of two nodes.
- **Cold and warm**: the cold run is the first in a new process or page, after loading the library (`loadMs` in the raw results). A native program has no cold run.
- **Matched time**: a library that takes a number of iterations runs twice, to its own stop and with the iterations that fill kosmeo's time ("in classic's time"). The second is judged on the drawing alone.
- **No answer in time**: a layout that runs out of time is reported so and isn't tried on larger graphs of the same kind. Where kosmeo finished, that counts as a win, and the tables say how many wins are of that sort.
- **Not judged**: a run that failed, which may be the harness's fault, and a matched run more than 1.25 times off kosmeo's time. Both stay in the table.
- **Fewer seeds for slow layouts**: a cell stops repeating once its runs took a minute, so the `Runs` column can differ between rows.

## Measures

One program, `rust/src/bin/score.rs`, scores every drawing with kosmeo's own measures. Lower is better for all.

| Measure | What it is |
| --- | --- |
| Crossings | Edge pairs that cross without sharing an end; in 3D as seen from the default camera |
| Stress | The mean of `((s d - h) / h)^2` over pairs of nodes `h` hops apart and drawn `d` apart, with the scale `s` that suits the drawing best; every pair up to 5,000 nodes, above that the pairs of 500 random nodes |
| Overlaps | Pairs of nodes of radius 7 that overlap once the drawing is fitted to a square (3D: a cube) with a cell of 60 per node. `layered`, `tree`, `balloon`, `circle`, `focus`, `grouped` and `kosmeo`: in the drawing as returned, since every library was given the node size or, where it takes none, drawn with room for it |
| Edge spread | The standard deviation of the edge lengths over their mean |
| Overlaps, edges alike | The same count with every drawing's mean edge at 55, kosmeo's default; shown, not judged |

**Edges are scored as straight lines**, for kosmeo and everyone else. `dot`, ELK and dagre also return bent routes around the nodes, which this doesn't credit: their `layered` drawings with routes can have fewer crossings than the table says.

`stress` and edge spread say little about a tree, a layered drawing or a circle, where rows, columns, rings and the rim decide the lengths. They are judged there all the same, so that no measure is dropped where kosmeo is behind.

**Memory is shown, not judged.** `native` and `python` give the peak of the whole process, the interpreter and its packages included, and `node` that of Node. `browser` gives the WebAssembly memory and the JavaScript heap after the run. On Linux a native program never shows less than the Python process that starts it, about 11 MB, so that number means "at most".

`results.json` also holds each run's angles below 25 degrees, width, height and all three overlap counts.

**A win takes both**: faster, and no measure worse. Where no other library has the layout, the table says "No competitor", which is not a win. Behind on everything that differs is a loss, and anything between is mixed. Values within 1 % count as equal.

## What is covered

`matrix.ts` lists the families, graphs and rivals. Covered: 2D `kosmeo`, `classic`, `multilevel`, `stress`, `springs`, `layered`, `tree`, `radial`, `balloon`, `circle`, `focus` and `grouped`, and 3D `classic`, `multilevel` and `stress`.

**Three other shapes of graph** run for `classic`, `multilevel`, `stress` and `kosmeo`, at fewer sizes so that a run stays affordable:

| Generated | What it is | Real |
| --- | --- | --- |
| `dense` | A random graph with 25 edges per node | `ams` |
| `bipartite` | A random graph between a quarter of the nodes and the rest, 4 edges per node | `flavor-bi`, which is dense too |
| `disconnected` | A random graph with 1 edge per node: one large part, many small ones and single nodes | `flavor`, in 6 parts |

Stress is taken within the parts, since nodes in different parts have no distance in hops. Parts that drift far apart show as overlaps instead: the fitted drawing leaves them little room. `s_gd2` refuses a graph in parts, so its run there has failed and isn't judged.

**Above 20,000 nodes only `mesh` and `tree` run**, at 50,000, for `classic`, `multilevel`, `tree` and `radial`. The random graphs cross so many edges there that counting them takes minutes for each drawing. A library that ran out of time or memory on a smaller graph isn't tried on these.

**`springs` is itself only below 1,000 nodes.** From there kosmeo draws it as `classic`, as it does for every user, so the larger graphs measure `classic` under its name. Below it, a run anneals node by node and is far slower than the force layouts beside it.

**`tree` runs twice.** `tree` is the preset as it is: it wraps wide trees into rows of subtrees, so that the drawing fits a screen, which no other library here does. `plain tree` turns that off and gives one row per level, as d3-hierarchy, igraph and Graphviz `dot` draw it, so the same work is compared too. d3-hierarchy's own tree object is made before the clock starts, as every library gets its input prepared, while kosmeo finds the tree in the edges within its time.

**`radial` counts overlaps in the fitted drawing**, unlike `tree`. d3-hierarchy and igraph take no node size, so the harness sets their rings 55 apart, and a count of the drawings as returned would judge that number. It is not in kosmeo's favour: kosmeo widens its rings until no nodes overlap, and fitting takes that room away again. The count as returned is in `results.json` (`overlaps_native`). Graphviz `twopi` and OGDF pick a central node as the root, so their drawings can have fewer rings; the others start at the tree's own root.

**`balloon` has one rival.** OGDF's `BalloonLayout` starts from the centre of the tree and shrinks each circle of children quickly, so its drawings of deep trees grow very wide. No JavaScript or Python library is known to draw balloon trees.

**`focus` is compared with other drawings in rings, not with the same drawing.** kosmeo puts the top node by PageRank in the middle and the others on rings by their hops from it. Graphviz `twopi` uses hops too, from a central node of its own choice. cytoscape.js `concentric` makes its rings by degree. No Python library is known to do either. As with `springs`, kosmeo anneals below 1,000 nodes and is slow there; from 1,000 nodes it builds the rings at once.

**`grouped` gives every library the same groups**: those of the generated `communities` graph, and the node types of the real ones. Graphviz `fdp` gets a cluster per group and cytoscape.js `fcose` a parent node. ForceAtlas2 (LinLog) pulls groups together without keeping them apart, so it isn't compared. The measures don't say whether the groups stay apart, which is what this layout is for: kosmeo and `fdp` keep them so, `fcose` lets them overlap on the larger graphs. As with `focus`, kosmeo anneals below 1,000 nodes and is slow there.

**The circles aren't all the same drawing.** kosmeo puts every node on one circle, ordered for few crossings. Graphviz `circo` orders for few crossings too, but draws a circle for each biconnected part. It runs out of time on most of the denser graphs, so the trees are there to compare the drawings. On the deep generated tree its drawing grows to billions of points across, and its text output keeps too few digits to tell close nodes apart: most of its overlaps there come from that. `flare`, a shallow tree, has none. cytoscape.js, NetworkX and igraph put every node on one circle in the order of the input, which takes next to no time. The last two return a radius of 1, which the harness scales so that neighbours are 28 apart. OGDF's `CircularLayout` also draws a circle for each biconnected part, with the smaller ones around the largest.

Not yet: the GPU.

**The views** (first frame, pan, zoom, pick, memory) are a second harness to come. They go in `views/` with their own matrix and page; the server, the graphs and the tables here can serve both.

## Add a library

1. Pin its exact version in `package.json`, `python/pyproject.toml`, `rust/Cargo.toml` or `ogdf/CMakeLists.txt`, and add its licence below.
2. Add its layout to `js/layouts.ts`, `python/cell.py` or `NATIVE` in `run.ts`.
3. Name it in `matrix.ts`, with a `*` when it takes a number of iterations.

## Licences

Read from each package at the pinned version. A library under the GPL runs in a process of its own and is never linked with, copied into or shipped in kosmeo.

| Library | Version | Licence |
| --- | --- | --- |
| d3-force, d3-hierarchy | 3.0.1, 3.1.3 | ISC |
| d3-force-3d | 3.0.8 | MIT |
| graphology, graphology-layout-forceatlas2 | 0.26.0, 0.10.1 | MIT |
| ngraph.forcelayout, ngraph.graph | 4.0.0, 20.1.2 | MIT, BSD-3-Clause |
| egraph (npm, crates.io, PyPI) | 6.0.0-rc.4 | MIT |
| WebCola | 3.4.0 | MIT |
| dagre | 3.1.4 | MIT |
| cytoscape.js, cytoscape-fcose | 3.35.1, 2.2.0 | MIT |
| elkjs | 0.12.2 | EPL-2.0 or GPL-3.0-or-later |
| Graphviz, as `@hpcc-js/wasm-graphviz` and as installed | 1.32.1, see the table | Apache-2.0 around EPL; EPL |
| OGDF | foxglove-202510 | GPL-2.0 or GPL-3.0 |
| NetworkX | 3.7 | BSD-3-Clause |
| python-igraph | 1.0.0 | GPL-2.0-or-later |
| s_gd2 | 1.8.1 | MIT |
| grandalf | 0.8 | GPL-2.0 or EPL-1.0 |
| esbuild, Playwright (the harness's own) | 0.28.2, 1.65.1 | MIT, Apache-2.0 |
