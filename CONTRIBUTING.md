# Contributing to kosmeo

## Setup

- **Rust:** the toolchain is pinned in `rust-toolchain.toml` (1.100.0); rustup installs it on your first build. The oldest supported is 1.99.1 (`rust-version`), which CI tests too.
- **WASM:** `rustup target add wasm32-unknown-unknown` and `cargo install wasm-bindgen-cli --version 0.2.130 --locked`.
- **Plain-JS build:** Node.js with `npx`. `scripts/build-wasm.sh` runs binaryen's `wasm-opt` and `wasm2js` from npm, pinned to `binaryen@132.0.0`; it is a build-time tool only, never a dependency of the package.
- **Python bindings:** `uv tool install maturin`, then `uv venv` and `maturin develop --uv` in `crates/bindings/python`.
- **Lab:** `uv run --with numpy --with networkx --with scipy python <script>` in `lab/` (it has no project file), and Graphviz (`neato`, `sfdp`) on `PATH`; see [lab/README.md](lab/README.md).
- **Hooks (optional):** `cargo install prek && prek install`.

## Checks

Run `./scripts/ci-local.sh` (or `.\scripts\ci-local.ps1`) before you open a PR; it mirrors `.github/workflows/ci.yml`: `cargo fmt --check`, `cargo clippy -D warnings` with all features and with each engine alone, `cargo test`, the lab's self-checks through `uv`, `typos` and `cargo deny`. Add `--full` (or `-Full`) to also build the WASM package and the Python wheel and run their checks; a missing tool skips its step with a message.

## Making changes

- **Commits:** conventional commits (`feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `perf:`, `ci:`).
- **Layout changes** start in the lab: a variant run on the test set against the presets and Graphviz, with the measures before and after. The engine follows the lab, and the lab checks the engine against its own numbers.
- **New dependencies, crates or features** are agreed in an issue first.
- **Errors** are typed variants of `LayoutError`, never strings; a layout that isn't built returns `NotImplemented`, never a made-up result.
- **Casts and allows** carry a `reason` that names the bound the code enforces.

## Adding a recipe

A recipe is a preset plus a few options, in one JSON file in [`recipes/`](recipes/README.md). Every recipe is checked in each pull request and before each release.

1. **Add `recipes/<name>.json`** with `name` (the file's name), `about` (one or two lines on when to use it), `preset` (one of the 12 presets) and `options`, with the JavaScript option names. A recipe may set `dials`, `compactness`, `start`, `treeStyle`, `treeDirection`, `layering`, `circleStart`, `circleLift`, `focusRings`, `hubs`, `clusterSeparation`, `edgeLength` and `seed`; ask in an issue to add another. Optionally add `graphs`, the test graphs it's meant for: `sample` (a 34-node knowledge graph), `karate` (Zachary's karate club), or `tree-<n>`, `dag-<n>`, `gnm-<n>`, `clustered-<n>` and `communities-<n>` with `n` up to 1,000. Without `graphs` it runs on `sample` and `karate`.
2. **Record it**: `cargo run --release -p kosmeo-test-graphs --example recipes -- --record`. This checks every recipe, lays yours out on its graphs, writes their crossings, overlaps, nodes on edges and hash into your file's `measured` block, and regenerates the table in `recipes/README.md`. It needs only Rust, so it runs on a fresh clone.
3. **Open a pull request** with your file and the README row. CI runs the same command without `--record`, as do `scripts/ci-local.sh` and the release workflow.

What each release checks, for every recipe:

- The file reads, its options are still accepted, and it lays out each of its graphs without an error.
- Crossings, overlaps and nodes on edges are no worse than its `measured` block, within 5 % or 1, whichever is larger. A recipe past that blocks the release until it's fixed or its author agrees to the new numbers.
- A moved hash alone is not a failure: engine tuning moves hashes. The check reports it, and the maintainers re-record it with the release.
- When an option is renamed or removed, the maintainers update every recipe that uses it in that release, with a changelog line.

## Docs preview

To see the home page's live layout locally, build the WebAssembly package (`scripts/build-wasm.sh`), copy `asset/`, `gpu/`, `js/` and `runner.js` from `crates/bindings/wasm/pkg/` into `docs/assets/kosmeo/` (ignored by git), then run `uvx zensical serve`.

## License

By contributing, you agree that your contributions are licensed under Apache-2.0.
