#!/usr/bin/env bash
# Tests scripts/check-versions.sh: which tags publish which side, and which version mismatches it refuses; a stub
# stands in for npm. Usage: bash scripts/test_check_versions.sh
set -u
CHECK="$(cd "$(dirname "$0")" && pwd)/check-versions.sh"
failed=0

# Every tree and the stub under one folder, removed on exit
base="$(mktemp -d)"
trap 'rm -rf "$base"' EXIT
# npm stands in for the registry: `npm view kosmeo@$RANGE version` prints $PUBLISHED, the versions that range reaches;
# any other query prints nothing, so a check asking for the wrong range fails
stub="$base/stub"
mkdir "$stub"
printf '%s
' '[ -n "${PUBLISHED:-}" ] && [ "$2" = "kosmeo@$RANGE" ] && echo "$PUBLISHED"' 'exit 0' > "$stub/npm.sh"
export KOSMEO_NPM="bash $stub/npm.sh" PUBLISHED=0.3.0 RANGE='~0.3.0'

# A tree holding the version files: engine version, kit version, the kit's kosmeo range, pyproject's version, and
# the engine's and the kit's jsr.json versions (each its package.json's unless given), and the engine's package.json
# version (the engine version unless given)
tree() {
  local dir
  dir="$(mktemp -d "$base/tree.XXXXXX")"
  mkdir -p "$dir/crates/bindings/python" "$dir/crates/bindings/wasm" "$dir/view"
  printf '[workspace.package]\nversion = "%s"\nedition = "2024"\n' "$1" > "$dir/Cargo.toml"
  printf '[project]\nname = "kosmeo"\nversion = "%s"\n' "${4:-$1}" > "$dir/crates/bindings/python/pyproject.toml"
  printf '{\n  "name": "kosmeo",\n  "version": "%s"\n}\n' "${7:-$1}" > "$dir/crates/bindings/wasm/package.json"
  printf '{\n  "name": "kosmeo-view",\n  "version": "%s",\n  "dependencies": {\n    "kosmeo": "%s"\n  }\n}\n' "$2" "$3" > "$dir/view/package.json"
  printf '{\n  "name": "@kosmeo/kosmeo",\n  "version": "%s"\n}\n' "${5:-${7:-$1}}" > "$dir/crates/bindings/wasm/jsr.json"
  printf '{\n  "name": "@kosmeo/view",\n  "version": "%s"\n}\n' "${6:-$2}" > "$dir/view/jsr.json"
  echo "$dir"
}

# name, tag, tree, expected exit (0 or 1), text the output must hold
expect() {
  local out status
  out="$(bash "$CHECK" "$2" "$3" 2>&1)"
  status=$?
  if [ "$4" = 0 ] && [ "$status" -ne 0 ]; then echo "FAIL $1: exit $status: $out"; failed=1; return; fi
  if [ "$4" = 1 ] && [ "$status" -eq 0 ]; then echo "FAIL $1: passed: $out"; failed=1; return; fi
  for want in $5; do
    if ! grep -qF -- "$want" <<< "$out"; then echo "FAIL $1: output lacks '$want': $out"; failed=1; return; fi
  done
  echo "ok    $1"
}

expect "a minor tag publishes both sides" v0.3.0 "$(tree 0.3.0 0.3.0 '~0.3.0')" 0 "engine=true view=true"
expect "a minor tag refuses a ^ range" v0.3.0 "$(tree 0.3.0 0.3.0 '^0.3.0')" 1 "^0.3.0"
expect "a minor tag refuses a kit at another version" v0.3.0 "$(tree 0.3.0 0.3.1 '~0.3.0')" 1 "view/package.json"
expect "a minor tag refuses pyproject behind" v0.3.0 "$(tree 0.3.0 0.3.0 '~0.3.0' 0.2.1)" 1 "pyproject.toml"
expect "an engine patch publishes the engine only" v0.3.1 "$(tree 0.3.1 0.3.0 '~0.3.0')" 0 "engine=true view=false"
expect "an engine patch refuses a kit on another minor" v0.3.1 "$(tree 0.3.1 0.4.0 '~0.4.0')" 1 "view/package.json"
expect "a kit patch publishes the kit only" view-v0.3.1 "$(tree 0.3.0 0.3.1 '~0.3.0')" 0 "engine=false view=true"
expect "a kit patch refuses an engine on another minor" view-v0.4.1 "$(tree 0.3.0 0.4.1 '~0.4.0')" 1 "Cargo.toml"
expect "a kit patch refuses a kit at another version" view-v0.3.2 "$(tree 0.3.0 0.3.1 '~0.3.0')" 1 "view/package.json"
expect "a kit patch refuses a ^ range" view-v0.3.1 "$(tree 0.3.0 0.3.1 '^0.3.0')" 1 "^0.3.0"
expect "a kit patch refuses a range on another minor" view-v0.4.1 "$(tree 0.4.0 0.4.1 '~0.3.0')" 1 "~0.3.0"
RANGE='~0.4.1' PUBLISHED=0.4.1 expect "a kit patch may ask for its own engine patch" view-v0.4.1 "$(tree 0.4.1 0.4.1 '~0.4.1')" 0 "engine=false view=true"
RANGE='~0.4.1' PUBLISHED=0.4.1 expect "a later kit patch may ask for an earlier engine patch" view-v0.4.2 "$(tree 0.4.1 0.4.2 '~0.4.1')" 0 "engine=false view=true"
expect "a kit patch refuses an engine patch newer than itself" view-v0.4.1 "$(tree 0.4.0 0.4.1 '~0.4.2')" 1 "W at most 1"
PUBLISHED= expect "a kit patch refuses a range npm cannot reach" view-v0.3.1 "$(tree 0.3.0 0.3.1 '~0.3.0')" 1 "kosmeo@~0.3.0"
expect "a kit tag on a minor is refused" view-v0.3.0 "$(tree 0.3.0 0.3.0 '~0.3.0')" 1 "view-v0.3.0"
expect "a prerelease of a minor is refused" v0.3.0-rc.0 "$(tree 0.3.0-rc.0 0.3.0-rc.0 '~0.3.0-rc.0')" 1 "not a release tag"
expect "a prerelease of a patch is refused" v0.3.1-rc.1 "$(tree 0.3.1-rc.1 0.3.0 '~0.3.0')" 1 "not a release tag"
expect "a kit prerelease is refused" view-v0.3.1-rc.1 "$(tree 0.3.0 0.3.1-rc.1 '~0.3.0')" 1 "not a release tag"
# A failure writes nothing to stdout, which the release job appends to $GITHUB_OUTPUT
out="$(bash "$CHECK" v0.3.0 "$(tree 0.3.0 0.3.1 '~0.3.0')" 2> /dev/null)"
if [ -n "$out" ]; then echo "FAIL a refusal keeps stdout empty: $out"; failed=1; else echo "ok    a refusal keeps stdout empty"; fi
expect "a minor tag refuses the engine's jsr.json behind" v0.3.0 "$(tree 0.3.0 0.3.0 '~0.3.0' 0.3.0 0.2.1)" 1 "crates/bindings/wasm/jsr.json"
expect "a minor tag refuses the kit's jsr.json behind" v0.3.0 "$(tree 0.3.0 0.3.0 '~0.3.0' 0.3.0 0.3.0 0.2.1)" 1 "view/jsr.json"
expect "an engine patch refuses its jsr.json behind" v0.3.1 "$(tree 0.3.1 0.3.0 '~0.3.0' 0.3.1 0.3.0)" 1 "crates/bindings/wasm/jsr.json"
expect "a kit patch refuses its jsr.json behind" view-v0.3.1 "$(tree 0.3.0 0.3.1 '~0.3.0' 0.3.0 0.3.0 0.3.0)" 1 "view/jsr.json"
expect "a minor tag refuses the engine's package.json behind" v0.3.0 "$(tree 0.3.0 0.3.0 '~0.3.0' '' '' '' 0.2.1)" 1 "crates/bindings/wasm/package.json"
expect "an engine patch refuses its package.json behind" v0.3.1 "$(tree 0.3.1 0.3.0 '~0.3.0' '' '' '' 0.3.0)" 1 "crates/bindings/wasm/package.json"
RANGE='~0.4.0' expect "a kit patch asks npm for its own range" view-v0.3.1 "$(tree 0.3.0 0.3.1 '~0.3.0')" 1 "kosmeo@~0.3.0"
expect "an unknown tag is refused" release-1 "$(tree 0.3.0 0.3.0 '~0.3.0')" 1 "release-1"

exit $failed
