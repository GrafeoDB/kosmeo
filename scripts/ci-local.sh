#!/usr/bin/env bash
# The checks of .github/workflows/ci.yml, locally: formatting and clippy (all features and each
# engine alone), tests, the lab's self-checks, typos and cargo-deny. With --full also the WASM
# package build and its checks, and the Python wheel's tests, lint and types (slow). A missing tool
# skips its step with a message instead of failing. Runs from any folder. Usage:
#
#   ./scripts/ci-local.sh            # quick: everything except the WASM and Python package builds
#   ./scripts/ci-local.sh --quick    # same as no flag
#   ./scripts/ci-local.sh --full     # everything CI runs

set -euo pipefail
# Every path below is relative to the repository root
cd "$(dirname "$0")/.."

FULL=0
for arg in "$@"; do
    case $arg in
        --full) FULL=1 ;;
        --quick) ;;
        *) echo "unknown argument: $arg (want --quick or --full)" >&2; exit 2 ;;
    esac
done

have() { command -v "$1" >/dev/null 2>&1; }
step() { printf '\n== %s ==\n' "$1"; }
# The .ts check scripts need Node's native type stripping: 22.18+ or 23+
node_modern() {
    have node || return 1
    node -e 'const [a, b] = process.versions.node.split(".").map(Number); process.exit(a > 22 || (a === 22 && b >= 18) ? 0 : 1)'
}

step "check: cargo fmt --check"
cargo fmt --all -- --check

step "check: clippy (workspace, all targets)"
cargo clippy --workspace --all-targets -- -D warnings
for features in "" "energy" "multilevel" "layered"; do
    cargo clippy -p kosmeo --no-default-features --features "$features" --all-targets -- -D warnings
done

step "test: cargo test --workspace"
cargo test --workspace

step "lab self-checks"
if have uv; then
    (cd lab && uv run --with numpy --with networkx --with scipy python test_energy.py)
    (cd lab && uv run --with numpy --with networkx --with scipy python test_graphs.py)
else
    echo "uv not found; skipped (CI runs the lab tests through uv)"
fi

step "policy: typos"
if have typos; then typos; else echo "typos not found; skipped"; fi

step "policy: cargo deny"
if have cargo-deny; then cargo deny check; else echo "cargo-deny not found; skipped"; fi

if [[ $FULL -eq 1 ]]; then
    step "wasm package"
    if node_modern && have wasm-bindgen && rustup target list --installed | grep -q wasm32-unknown-unknown; then
        ./scripts/build-wasm.sh
        node scripts/check-wasm.ts
        # The main entry switches to the plain-JS build where WebAssembly is refused (design section 13)
        node scripts/check-fallback.ts
        # The option surface and runLayout, on each of the four entries
        for entry in crates/bindings/wasm/pkg/wasm.js crates/bindings/wasm/pkg/index.js crates/bindings/wasm/pkg/js/index.js crates/bindings/wasm/pkg/asset/index.js; do
            node scripts/check-options.ts "$entry"
            node scripts/check-runner.ts "$entry"
        done
        # Native, WASM (inlined and as a file) and the plain-JS build must give the same bytes (design section 11)
        mkdir -p target/identical
        cargo run --release -p kosmeo-test-graphs --example identical -- target/identical
        node scripts/check-identical.ts target/identical
        node scripts/check-identical.ts target/identical crates/bindings/wasm/pkg/js/index.js
        node scripts/check-identical.ts target/identical crates/bindings/wasm/pkg/asset/index.js
    else
        echo "node 22.18+, wasm-bindgen or the wasm32 target is missing; skipped"
    fi

    step "python package"
    if have maturin && have uv; then
        (cd crates/bindings/python && maturin build --release --out dist)
        uv run --no-project --python 3.13 --with "$(ls crates/bindings/python/dist/*.whl)" \
            --with networkx --with igraph --with numpy --with pytest pytest crates/bindings/python/tests
        # ruff and ty against the built wheel so the native _kosmeo import resolves; versions as ci.yml pins them
        (cd crates/bindings/python &&
            uvx ruff@0.17.6 check &&
            uvx ruff@0.17.6 format --check &&
            uvx --with "$(ls dist/*.whl)" --with pytest --with networkx --with igraph "ty==1.0.0" check python tests)
    else
        echo "maturin or uv missing; skipped"
    fi
fi

echo "All checks passed"
