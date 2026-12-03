# Changelog

All notable changes to kosmeo, graph layout for node-link views.

## [0.2.0] - Unreleased (aiming for 2026-12-04)

Feature complete (for now) and initial polish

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
