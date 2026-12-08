#!/usr/bin/env bash
# Builds the engine package (scripts/build-wasm.sh) only when what it is built from changed since the last build here:
# the files of CI's engine-pkg cache key, hashed by content, and the compiler and wasm-bindgen versions, against what
# target/ stored after the last build.
# Run before the kit's tests, so they never run on a stale engine and an unchanged one isn't built again.
set -euo pipefail
cd "$(dirname "$0")/.."

PKG="crates/bindings/wasm/pkg"
STAMP="target/engine-pkg.inputs"
# The engine-pkg key's files, as .github/workflows/ci.yml lists them in each hashFiles(...); `--check` (run by CI's
# Policy job) fails when a copy there names other files
KEY=(crates Cargo.lock rust-toolchain.toml scripts/build-wasm.sh scripts/build_js.py scripts/inline_wasm.py
  scripts/self_types.py Cargo.toml .cargo LICENSE NOTICE)
if [ "${1:-}" = "--check" ]; then
  want="$(printf '%s\n' "${KEY[@]}" | sort)"
  bad=0
  copies=0
  while IFS= read -r line; do
    copies=$((copies + 1))
    got="$(grep -o "'[^']*'" <<< "$line" | tr -d "'" | sed 's|/\*\*$||' | sort)"
    if [ "$got" != "$want" ]; then
      echo "the engine-pkg key in ci.yml names other files than scripts/engine-fresh.sh: $line"
      bad=1
    fi
  done < <(grep -o 'engine-pkg-[^"]*hashFiles([^)]*)' .github/workflows/ci.yml)
  if [ "$copies" -eq 0 ]; then
    echo "no engine-pkg key found in .github/workflows/ci.yml"
    bad=1
  fi
  echo "engine-pkg key: $copies copies in ci.yml checked"
  # ci.yml's RUST installs the toolchain and rust-toolchain.toml pins it locally: one version in both
  # Any indent, either quote or none, a trailing comment: a reformat doesn't read as a missing version
  value() { sed -nE "s/^[[:space:]]*$1[[:space:]]*[:=][[:space:]]*[\"']?([^\"'[:space:]#]+).*/\1/p" "$2" | head -n 1; }
  ci_rust="$(value RUST .github/workflows/ci.yml)"
  channel="$(value channel rust-toolchain.toml)"
  if [ -z "$ci_rust" ] || [ "$ci_rust" != "$channel" ]; then
    echo "RUST in ci.yml (${ci_rust:-none}) is not rust-toolchain.toml's channel (${channel:-none})"
    bad=1
  fi
  exit "$bad"
fi
# sha256sum, or macOS's shasum where it is missing
sha() { if command -v sha256sum > /dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi; }
# Tracked and new files, never ignored ones (pkg/)
inputs="$(git ls-files -z -co --exclude-standard -- "${KEY[@]}" | sort -z \
  | while IFS= read -r -d '' f; do if [ -f "$f" ]; then sha -- "$f"; fi; done | sha | cut -d' ' -f1)"
# The tools it is built with, as CI's key names its pinned ones: a new compiler or wasm-bindgen builds it again
inputs="$inputs $(rustc --version) $(wasm-bindgen --version 2> /dev/null || echo "no wasm-bindgen")"

if [ -f "$PKG/kosmeo.js" ] && [ -f "$STAMP" ] && [ "$(cat "$STAMP")" = "$inputs" ]; then
  echo "engine package is up to date ($PKG)"
  exit 0
fi
bash scripts/build-wasm.sh
mkdir -p target
echo "$inputs" > "$STAMP"
