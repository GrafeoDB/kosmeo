#!/usr/bin/env bash
# The checks of .github/workflows/ci.yml, locally: formatting and clippy (all features and each
# engine alone), tests, the recipes, the publish order, the lab's self-checks, typos and cargo-deny.
# With --full also the WASM package build and its checks, and the Python wheel's tests, lint and
# types (slow). A missing tool skips its step with a message instead of failing. Runs from any
# folder. Usage:
#
#   ./scripts/ci-local.sh            # quick: everything except the WASM and Python package builds
#   ./scripts/ci-local.sh --quick    # same as no flag
#   ./scripts/ci-local.sh --full     # everything CI runs
#
# --full rebuilds the WASM package only when a Rust crate (other than the Python binding) or a build
# script is newer than it, and reruns its checks and the site's node tests only when the package or a
# check script is newer than their last pass (target/js-checks.ok; delete it to force them).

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
# True when the file $1 exists and is newer than every file under the other paths
fresh() { [[ -e $1 ]] && [[ -z $(find "${@:2}" -type f -newer "$1" -print -quit) ]]; }
PKG=crates/bindings/wasm/pkg/kosmeo.js

step "check: cargo fmt --check"
cargo fmt --all -- --check

step "check: clippy (workspace, all targets)"
cargo clippy --workspace --all-targets -- -D warnings
for features in "" "energy" "multilevel" "layered"; do
    cargo clippy -p kosmeo --no-default-features --features "$features" --all-targets -- -D warnings
done

step "test: cargo test --workspace"
cargo test --workspace
# Every engine on its own, and none: the tests gated on an engine must still pass without the others
for features in "" "energy" "multilevel" "layered"; do
    cargo test -p kosmeo --no-default-features --features "$features"
done

step "recipes"
cargo run --release -p kosmeo-test-graphs --example recipes

step "publish order"
# python3 where it runs (Linux, macOS), python where only that does (Windows)
if python3 -c "" 2>/dev/null; then PY=python3; elif have python; then PY=python; else PY=""; fi
if [[ -n $PY ]]; then
    "$PY" scripts/test_publish_order.py
    "$PY" scripts/test_self_types.py
    "$PY" scripts/test_check_jsr.py
else echo "python not found; skipped (CI runs it)"; fi

step "lab self-checks"
if have uv; then
    (cd lab && uv run --with numpy --with networkx --with scipy python test_energy.py)
    (cd lab && uv run --with numpy --with networkx --with scipy python test_graphs.py)
else
    echo "uv not found; skipped (CI runs the lab tests through uv)"
fi

step "repo scripts"
bash scripts/test_ci_changes.sh
bash scripts/test_check_versions.sh
bash scripts/check-view-boundary.sh imports

step "policy: typos"
if have typos; then typos; else echo "typos not found; skipped"; fi

step "policy: cargo deny"
if have cargo-deny; then cargo deny check; else echo "cargo-deny not found; skipped"; fi

if [[ $FULL -eq 1 ]]; then
    step "wasm package"
    if node_modern && have wasm-bindgen && rustup target list --installed | grep -q wasm32-unknown-unknown; then
        if fresh "$PKG" crates/kosmeo* crates/bindings/wasm/src crates/bindings/wasm/Cargo.toml crates/bindings/wasm/*.ts crates/bindings/wasm/package.json Cargo.toml Cargo.lock LICENSE NOTICE .cargo/config.toml rust-toolchain.toml scripts/build-wasm.sh scripts/build_js.py scripts/inline_wasm.py crates/bindings/wasm/jsr.json scripts/self_types.py; then
            echo "package is newer than its sources; build skipped, size gate on the built package"
            ./scripts/build-wasm.sh --size-only
        else
            # Every entry (four WASM builds and four plain-JS builds): the engine entries share the facade, the
            # core and the bindings, so a change to one entry's sources alone is rare
            BUILD_START=$(date +%s)
            ./scripts/build-wasm.sh
            echo "wasm package built in $(( $(date +%s) - BUILD_START )) s"
        fi
    fi
    if node_modern && fresh target/js-checks.ok crates/bindings/wasm/pkg scripts docs recipes examples; then
        echo "package, check scripts and site unchanged since their last pass; JS checks skipped"
    elif node_modern && [[ -e $PKG ]]; then
        node scripts/check-wasm.ts
        # The main entry switches to the plain-JS build where WebAssembly is refused (design section 13)
        node scripts/check-fallback.ts
        # What JSR gets: npm's exports without the JS fallback, within JSR's size limits
        if [[ -n $PY ]]; then "$PY" scripts/check_jsr.py crates/bindings/wasm/pkg; else echo "python not found; JSR check skipped (CI runs it)"; fi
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
        # Each engine entry on the cases of the presets it draws
        for engine in energy force layered; do
            node scripts/check-identical.ts target/identical crates/bindings/wasm/pkg/$engine/kosmeo.js
        done
        # The site's gallery and stage
        node --test scripts/gallery.test.ts scripts/examples.test.ts scripts/stage.test.ts scripts/orbit.test.ts scripts/look.test.ts
        # Without python the JSR check didn't run: no stamp, so the next run doesn't skip it
        if [[ -n $PY ]]; then touch target/js-checks.ok; fi
    else
        echo "node 22.18+, wasm-bindgen or the wasm32 target is missing; skipped"
    fi

    step "kit (kosmeo-view)"
    if node_modern && [[ -e $PKG ]]; then
        # As CI installs: the lockfile as it is, never updated (a dev server holding node_modules open on Windows fails it)
        npm ci --no-audit --no-fund
        # The engine's adapters, which need the workspace's dev dependencies
        node scripts/check-graphology.ts
        node scripts/check-adapters.ts
        npx tsc -p scripts/adapter-types
        # Needs Playwright's Chromium (npx -w kosmeo-view playwright install chromium)
        if node -e 'const { chromium } = require("playwright"); process.exit(require("fs").existsSync(chromium.executablePath()) ? 0 : 1)'; then
            node scripts/check-bundlers.ts
            node scripts/check-gpu.ts --software uniform-1000 "weights 1 to 100" "every option" "half the nodes" "5 nodes" device
        else echo "Playwright's Chromium not installed; bundler and GPU checks skipped (CI runs them)"; fi
        bash scripts/test_check_view_boundary.sh
        bash scripts/check-view-boundary.sh
        npm run view:typecheck
        npm run view:lint
        npm run view:test
        npm run view:build
        npm run view:size
        if [[ -n $PY ]]; then "$PY" scripts/check_jsr.py view; fi
        # Both npm packages hold what they should, and JSR's dry run of the kit
        npm pack --dry-run -w kosmeo -w kosmeo-view
        (cd view && npx -y jsr@0.14.3 publish --dry-run)
        # The screenshot baselines are Linux renders: Playwright runs in Docker off Linux
        if [[ $(uname -s) == Linux ]] || docker info >/dev/null 2>&1; then npm run view:e2e
        else echo "Docker not running; screenshot tests skipped (CI runs them)"; fi
    else
        echo "node 22.18+ or the built engine package is missing; skipped"
    fi

    step "python package"
    if have maturin && have uv; then
        # A wheel of an earlier version would be tested too: build into an emptied folder
        rm -f crates/bindings/python/dist/*.whl
        (cd crates/bindings/python && maturin build --release --out dist)
        uv run --no-project --python 3.13 --with "$(ls crates/bindings/python/dist/*.whl)" \
            --with networkx --with igraph --with numpy --with pytest pytest crates/bindings/python/tests
        # The lab's check of the Rust engine through the same wheel
        uv run --no-project --python 3.13 --with "$(ls crates/bindings/python/dist/*.whl)" \
            --with numpy --with networkx --with scipy python lab/test_rust.py
        # ruff and ty against the built wheel so the native _kosmeo import resolves; versions as ci.yml pins them
        (cd crates/bindings/python &&
            uvx ruff@0.17.6 check &&
            uvx ruff@0.17.6 format --check &&
            uvx --with "$(ls dist/*.whl)" --with pytest --with networkx --with igraph "ty==1.0.0" check python tests)
        # The sdist holds no build output, with the wheel just built sitting in dist/
        uv run --no-project python scripts/test_check_sdist.py
        rm -rf target/sdist && uvx maturin sdist -m crates/bindings/python/Cargo.toml --out target/sdist
        uv run --no-project python scripts/check_sdist.py target/sdist/*.tar.gz
    else
        echo "maturin or uv missing; skipped"
    fi
fi

echo "All checks passed"
