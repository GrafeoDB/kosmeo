#!/usr/bin/env bash
# Tests scripts/ci-changes.sh: which CI flags a set of changed paths sets.
# Usage: bash scripts/test_ci_changes.sh
set -u
CHANGES="$(cd "$(dirname "$0")" && pwd)/ci-changes.sh"
failed=0

# name, expected "flag=value ..." (only the flags that must be true; every other flag must be false), changed paths
expect() {
  local name="$1" want="$2"
  shift 2
  local out
  out="$(printf '%s\n' "$@" | bash "$CHANGES" 2>&1)"
  for flag in engine python wasm view docs lab rust; do
    local expected=false
    [[ " $want " == *" $flag "* ]] && expected=true
    if ! grep -qx "$flag=$expected" <<< "$out"; then
      echo "FAIL $name: expected $flag=$expected, got: $(tr '\n' ' ' <<< "$out")"
      failed=1
      return
    fi
  done
  echo "ok    $name"
}

ALL="engine python wasm view docs lab rust"
expect "a kit file sets only view" "view" "view/src/GraphView.tsx"
expect "the Python binding's Rust sets python and rust" "python rust" "crates/bindings/python/src/lib.rs"
expect "the Python binding's Python sets python" "python" "crates/bindings/python/python/kosmeo/networkx.py"
expect "the WASM binding sets wasm and view" "wasm view" "crates/bindings/wasm/runner.ts"
expect "the WASM binding's Rust also sets rust" "wasm view rust" "crates/bindings/wasm/src/lib.rs"
expect "an engine crate sets engine, python, wasm, view" "engine python wasm view rust" "crates/kosmeo-core/src/lib.rs"
expect "a recipe sets the engine's four" "engine python wasm view" "recipes/kosmeo-sample.json"
expect "Cargo.lock sets the engine's four and rust" "engine python wasm view rust" "Cargo.lock"
expect "rust-toolchain.toml sets the engine's four" "engine python wasm view" "rust-toolchain.toml"
expect "deny.toml sets the engine's four" "engine python wasm view" "deny.toml"
expect "a WASM build script sets wasm and view" "wasm view" "scripts/build-wasm.sh"
expect "a check script sets wasm and view" "wasm view" "scripts/check-options.ts"
expect "the adapter types fixture sets wasm and view" "wasm view" "scripts/adapter-types/fixture.ts"
expect "the bundlers' page sets wasm and view" "wasm view" "scripts/bundlers/page.js"
expect "the JSR types step sets wasm and view" "wasm view" "scripts/self_types.py"
expect "the JSR check sets wasm and view" "wasm view" "scripts/check_jsr.py"
expect "the sdist check sets python" "python" "scripts/check_sdist.py"
expect "the publish order sets engine" "engine" "scripts/publish_order.py"
expect "the lab sets lab" "lab" "lab/energy.py"
expect "the benchmarks set nothing" "" "bench/run.ts" "bench/README.md" "bench/rust/src/lib.rs"
expect "a docs page sets docs" "docs" "docs/index.md"
expect "the root README sets docs" "docs" "README.md"
expect "mkdocs.yml sets docs" "docs" "mkdocs.yml"
expect "the root lockfile sets every flag" "$ALL" "package-lock.json"
expect "a workflow sets every flag" "$ALL" ".github/workflows/ci.yml"
expect "an unknown folder sets every flag" "$ALL" "new-folder/x.txt"
expect "the pre-commit config sets every flag" "$ALL" ".pre-commit-config.yaml"
expect "the licence sets every flag" "$ALL" "LICENSE"
expect "a path with a space sets every flag" "$ALL" "new folder/x.txt"
expect "a path git quotes sets every flag" "$ALL" '"view/été.ts"'
expect "two areas set both" "view docs" "view/README.md" "docs/api.md"
expect "a rename's old and new side both count" "engine python wasm view rust" "crates/kosmeo-core/src/x.rs" "view/src/x.rs"
expect "no change sets nothing" ""

out="$(bash "$CHANGES" --all 2>&1)"
if [ "$(grep -c '=true$' <<< "$out")" = 7 ]; then echo "ok    --all sets every flag"; else echo "FAIL --all: $out"; failed=1; fi

exit $failed
