#!/usr/bin/env bash
# Builds the engine package (scripts/build-wasm.sh) only when what it is built from changed since the last build here:
# the files of CI's engine-pkg cache key, hashed by content, and the compiler and wasm-bindgen versions, against what
# target/ stored after the last build.
# Run before the kit's tests, so they never run on a stale engine and an unchanged one isn't built again.
set -euo pipefail
cd "$(dirname "$0")/.."

PKG="crates/bindings/wasm/pkg"
STAMP="target/engine-pkg.inputs"
# Keep in step with the engine-pkg key in .github/workflows/ci.yml; tracked and new files, never ignored ones (pkg/)
inputs="$(git ls-files -z -co --exclude-standard -- crates Cargo.lock rust-toolchain.toml scripts/build-wasm.sh \
  scripts/build_js.py scripts/inline_wasm.py scripts/self_types.py Cargo.toml .cargo LICENSE NOTICE | sort -z \
  | while IFS= read -r -d '' f; do if [ -f "$f" ]; then sha256sum -- "$f"; fi; done | sha256sum | cut -d' ' -f1)"
# The tools it is built with, as CI's key names its pinned ones: a new compiler or wasm-bindgen builds it again
inputs="$inputs $(rustc --version) $(wasm-bindgen --version 2> /dev/null || echo "no wasm-bindgen")"

if [ -f "$PKG/kosmeo.js" ] && [ -f "$STAMP" ] && [ "$(cat "$STAMP")" = "$inputs" ]; then
  echo "engine package is up to date ($PKG)"
  exit 0
fi
bash scripts/build-wasm.sh
mkdir -p target
echo "$inputs" > "$STAMP"
