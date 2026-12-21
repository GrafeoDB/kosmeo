# Performance

Where a layout's time goes in the browser, measured on this page for `classic` (the force engine) and `kosmeo` (the energy engine), on the shared [test graphs](test-graphs.md). The `classic` and `kosmeo` sections were measured before kosmeo 0.4.0's speed work and are the baseline for it: 0.4.0 itself is faster. The [GPU section](#on-the-gpu) has 0.4.0's own times.

## How it was measured

- **The engine alone**: the WebAssembly build in Node 22, stepped the way the package's runner steps it (an energy run in chunks of up to 16 moves, a force run one iteration per call), with V8's sampling profiler attached. The phases group the profile's samples by the function they landed in and its callers. The script is `scripts/where-time-goes.ts`; it changes no engine code.
- **Call to drawn**: kosmeo-view's demo page in Chromium at 1440 by 900, from the call to the final positions on screen, as the view's own timing reports it, on the demo's own generated graph of each size (its captions differ from the test graphs', so its times do too). Warm runs only: the first run on a page also starts the worker and compiles the module.
- **The profiler's cost**: the same runs without it take 0 to 8 % less.
- **The machine**: one desktop, Windows 11, one core per run. Times on other machines differ; the shares and the way they grow with size are what carry over.

The test graphs have about 4 edges per node (`clustered` has communities, `gnm` is uniform random); the 1,000-node rows also have a dense graph with 25 edges per node.

## classic

Measured before 0.4.0's speed work: a baseline, to be measured again.

| Graph | Setup | Stepping | `result()` | Longest step call |
| --- | ---: | ---: | ---: | ---: |
| clustered, 1,000 / 4,000 | 1.4 ms | 96 ms | 91 ms | 0.8 ms |
| clustered, 9,001 / 36,004 | 23 ms | 557 ms | 335 ms | 6.2 ms |
| clustered, 20,000 / 80,000 | 43 ms | 611 ms | 400 ms | 13 ms |
| gnm, 20,000 / 80,000 | 40 ms | 588 ms | 375 ms | 15 ms |
| dense gnm, 1,000 / 25,000 | 7.9 ms | 287 ms | 300 ms | 0.8 ms |

Where stepping and `result()` spend their time:

| Graph | Barnes-Hut repulsion | Spring forces and moves | Barnes-Hut tree build | Measures in `result()` |
| --- | ---: | ---: | ---: | ---: |
| clustered, 1,000 / 4,000 | 30 % | 7 % | 10 % | 44 % |
| clustered, 9,001 / 36,004 | 36 % | 16 % | 9 % | 35 % |
| clustered, 20,000 / 80,000 | 30 % | 25 % | 8 % | 35 % |

- **The repulsion walk is the largest part of the layout itself**, at 30 to 36 %, and the part a GPU pass would take over.
- **`result()` counts crossings, overlaps and the other measures** under a fixed work budget, so it costs 300 to 400 ms at every size from 9,000 nodes, a third of a direct call's time. A caller that doesn't read them sets `measures: false`; with a frame they are skipped already, which is why kosmeo-view pays nothing for them.
- **Step calls stay short**: the longest is 15 ms at 20,000 nodes, so a page that runs the engine on its main thread still draws between steps.

Call to drawn in kosmeo-view, warm:

| Graph | Call to drawn | Of which the layout |
| --- | ---: | ---: |
| 1,000 / 4,000 | 277 ms | 105 ms (and a 165 ms ease into the final positions) |
| 9,001 / 36,004 | 666 ms | 582 ms |
| 20,000 / 80,000 | 810 to 1,000 ms | 660 to 690 ms |

At 9,001 nodes each progress frame the view draws holds the main thread for about 40 ms.

## kosmeo

Measured before 0.4.0's speed work: a baseline, to be measured again.

The tables in this section measure the exact energy engine, which `detail: "full"` keeps at every size. Under the default `detail: "auto"`, `kosmeo` takes the coarse path above 300 nodes (see below), and these test graphs, at 4 edges per node, draw as `classic` there.

Long runs were stopped after 60 s of stepping (then `finish()`), so for those the table gives how far the run got; the shares below hold either way.

| Graph | Setup | Stepping | Longest step call |
| --- | ---: | ---: | ---: |
| clustered, 1,000 / 4,000 | 0.4 s | 51 s, the whole run | 0.26 s |
| gnm, 1,000 / 4,000 | 0.9 s | 61 s for 37 % of the run | 0.4 s |
| dense gnm, 1,000 / 25,000 | 48 s | 86 s for 13 % of the run | 20 s |
| clustered, 9,001 / 36,004 | 62 s | 69 s for 0.4 % of the run | 24 s |
| clustered, 20,000 / 80,000 | 367 s | one step call of 148 s | 148 s |
| gnm, 20,000 / 80,000 | 914 s | one step call of 381 s | 381 s |

Where setup and stepping spend their time:

| Graph | Crossing checks | Node on edge | Captions | Other terms | Scene and grid | Measures |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| clustered, 1,000 / 4,000, stepping | 47 % | 10 % | 10 % | 14 % | 10 % | 2 % |
| dense gnm, 1,000 / 25,000, setup | 78 % | 2 % | 2 % | 4 % | 12 % | 1 % |
| clustered, 9,001 / 36,004, setup | 37 % | 13 % | 11 % | 19 % | 15 % | 1 % |
| clustered, 20,000 / 80,000, setup | 37 % | 14 % | 11 % | 19 % | 15 % | 0 % |

- **Crossing checks are the largest part at every size**: each move tests the moving node's edges against every edge near them, and setup and every scale step test all pairs once. On a dense graph that is most of the time.
- **Setup grows with the crossings of the starting layout**, and the scene's grid with the length of the edges: a long edge is entered in every cell it passes. Barnes-Hut repulsion, which a GPU pass would speed up, is under 2 % of `kosmeo`'s time.
- **A single step call can run for seconds** (20 s on the dense graph at 1,000 nodes, minutes at 20,000), when it holds a scale step that recounts every pair.

Call to drawn in kosmeo-view, with its default 30 s time limit:

| Graph | Call to drawn | Of which setup |
| --- | ---: | ---: |
| 1,000 / 4,000 | 30.8 s (the time limit) | 0.4 s |
| 9,001 / 36,004 | 71.8 s | 32.9 s |

The time limit stops the stepping, not setup, and `finish()` adds its last scale step on top: at 9,001 nodes a 30 s limit took 72 s.

## kosmeo's coarse path

From 0.4.0, `kosmeo` under `detail: "auto"` lays out a graph above `tuning.coarseTarget` nodes (300 by default) on a coarse graph of about that many nodes, then refines it with `classic`'s forces. On the 2,890-node human pathways graph from the home page (2,934 edges), in the WebAssembly build, the exact engine took 22.9 s in 0.3.x:

| Layout | Time | Overlaps | Crossings |
| --- | ---: | ---: | ---: |
| `kosmeo`, coarse path | 1.09 s | 0 | 186 |
| `kosmeo`, coarse path, 2.5D | 1.64 s | 0 | 120 |
| `kosmeo`, coarse path, 3D | 2.7 s | 0 | 0 |
| `classic` | 58 ms | 1,001 | 6,358 |

Natively, on two more real graphs:

| Graph | Coarse path | Crossings | Overlaps | `classic`'s crossings | `classic`'s overlaps |
| --- | ---: | ---: | ---: | ---: | ---: |
| US counties, 3,109 / 9,231 | 1.5 s | 208 | 55 | 222 | 58 |
| commanche, 7,920 / 11,880 | 2.1 s | 3,801 | 395 | 4,076 | 391 |

A graph whose coarse graph keeps more than 3 edges per node (0.4.0 drew it as `classic`) has the coarse graph laid out by `classic`'s forces from 0.4.1: random and dense graphs coarsen into near-complete graphs, where the energy engine has no structure to work with and takes seconds.

## On the GPU

From 0.4.0, `runLayout` can hand whole levels of 2D `classic` and `multilevel`, and the descent of `stress`, to the GPU, with the same positions to the byte ([`device`](api.md#gpu)). Each time is how long a call to `runLayout` takes until it returns the result: the shortest of at least 5 runs in Chrome, on a page whose GPU is already open, on a desktop with an RTX 4090, for graphs with 4 edges per node:

| Graph | `"cpu"` | `"auto"` |
| --- | ---: | ---: |
| `classic`, uniform, 4,000 | 376 ms | 377 ms |
| `classic`, uniform, 9,000 | 558 ms | 436 ms |
| `classic`, uniform, 20,000 | 604 ms | 553 ms |
| `classic`, clustered, 4,000 | 261 ms | 241 ms |
| `classic`, clustered, 9,000 | 524 ms | 408 ms |
| `classic`, clustered, 20,000 | 637 ms | 475 ms |
| `multilevel`, uniform, 4,000 | 444 ms | 451 ms |
| `multilevel`, uniform, 9,000 | 623 ms | 448 ms |
| `multilevel`, uniform, 20,000 | 698 ms | 526 ms |
| `multilevel`, clustered, 4,000 | 469 ms | 379 ms |
| `multilevel`, clustered, 9,000 | 538 ms | 402 ms |
| `multilevel`, clustered, 20,000 | 539 ms | 391 ms |
| `stress`, uniform, 4,000 | 1,186 ms | 1,109 ms |
| `stress`, uniform, 9,000 | 1,343 ms | 1,277 ms |
| `stress`, uniform, 20,000 | 1,965 ms | 1,754 ms |
| `stress`, clustered, 4,000 | 1,025 ms | 969 ms |
| `stress`, clustered, 9,000 | 1,396 ms | 1,309 ms |
| `stress`, clustered, 20,000 | 2,001 ms | 1,756 ms |

- **`classic` and `multilevel` gain from 9,000 nodes**: a run takes 8 to 28 % less time than on the CPU there. At 4,000 nodes the gain is at most 19 % and often nothing, and `stress` gains 5 to 12 %.
- **60 to 170 ms of each time on the CPU is `result()`'s measures**, which stay there under every `device`; `measures: false` skips them.
- **Larger budgets gain more**, as the GPU then does a larger share of the work.
- **Levels below 3,000 nodes stay on the CPU** under `"auto"`: starting and reading back a level costs more than the GPU saves there, so `device: "gpu"`, which sends every level, is slower than the CPU at the default budget.
- **An integrated GPU gains nothing**: on the same desktop's AMD RDNA 2 graphics, levels are slower than on the CPU at nearly every size up to 20,000 nodes. `"auto"` measures that and stays on the CPU, within 3 % of `"cpu"`.
- **A page's first run usually ends on the CPU**, as the GPU takes 0.3 to 0.6 s to open in Chrome and about 1.3 s in Firefox; opening it made that run up to about 10 % slower in most cases. A GPU that was idle for a few seconds also needs 0.3 s to reach its speed, so a run after a pause often ends on the CPU too, within 5 % of its time there.

## What this means for 0.4.0

- **`classic` on the GPU**: the repulsion walk is a third of its layout time and grows with size, so it was the first pass to move.
- **`kosmeo` scales by coarsening, not by the GPU**: its time is in the crossing term and the scene's spatial index, not in repulsion, so the coarse path keeps the energy engine to a few hundred nodes and leaves the rest to `classic`'s forces. The exact engine keeps to the time limit better too: in kosmeo-view, whose limit is 30 s, 9,001 nodes end after 33 s instead of 72 s, and 20,000 nodes after 43 s.
