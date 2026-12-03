# Contributing to kosmeo

## Setup

- **Rust:** the toolchain is pinned in `rust-toolchain.toml` (1.100.0); rustup installs it on your first build.
- **WASM:** `rustup target add wasm32-unknown-unknown` and `cargo install wasm-bindgen-cli --version 0.2.130 --locked`.
- **Plain-JS build:** Node.js with `npx`. `scripts/build-wasm.sh` runs binaryen's `wasm-opt` and `wasm2js` from npm, pinned to `binaryen@132.0.0`; it is a build-time tool only, never a dependency of the package.
- **Python bindings:** `uv pip install maturin`, then `maturin develop` in `crates/bindings/python`.
- **Lab:** `uv pip install numpy networkx`, and Graphviz (`neato`, `sfdp`) on `PATH`; see [lab/README.md](lab/README.md).
- **Hooks (optional):** `cargo install prek && prek install`.

## Checks

Run `./scripts/ci-local.sh` (or `.\scripts\ci-local.ps1`) before you open a PR; it mirrors `.github/workflows/ci.yml`: `cargo fmt --check`, `cargo clippy -D warnings` with all features and with each engine alone, `cargo test`, the lab's self-checks through `uv`, `typos` and `cargo deny`. Add `--full` (or `-Full`) to also build the WASM package and the Python wheel and run their checks; a missing tool skips its step with a message.

## Making changes

- **Commits:** conventional commits (`feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `perf:`, `ci:`).
- **Layout changes** start in the lab: a variant run on the test set against the presets and Graphviz, with the measures before and after. The engine follows the lab, and the lab checks the engine against its own numbers.
- **New dependencies, crates or features** are agreed in an issue first.
- **Errors** are typed variants of `LayoutError`, never strings; a layout that isn't built returns `NotImplemented`, never a made-up result.
- **Casts and allows** carry a `reason` that names the bound the code enforces.

## Docs preview

To see the home page's live layout locally, build the WebAssembly package (`scripts/build-wasm.sh`), copy `asset/`, `js/` and `runner.js` from `crates/bindings/wasm/pkg/` into `docs/assets/kosmeo/` (ignored by git), then run `uvx zensical serve`.

## License

By contributing, you agree that your contributions are licensed under Apache-2.0.
