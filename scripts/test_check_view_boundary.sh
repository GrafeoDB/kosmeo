#!/usr/bin/env bash
# Tests scripts/check-view-boundary.sh on throwaway trees: the engine never imports the kit, and the kit's
# `kosmeo` is the workspace engine, not a registry copy. Usage: bash scripts/test_check_view_boundary.sh
set -u
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CHECK="$ROOT/scripts/check-view-boundary.sh"
failed=0
# Every tree under one folder, removed on exit
base="$(mktemp -d)"
trap 'rm -rf "$base"' EXIT

# A minimal tree: the two scanned folders and node_modules/kosmeo linked to the engine package folder
tree() {
  local dir
  dir="$(mktemp -d "$base/tree.XXXXXX")"
  mkdir -p "$dir/crates/kosmeo/src" "$dir/crates/bindings/wasm/pkg" "$dir/scripts" "$dir/node_modules" "$dir/elsewhere"
  echo 'pub fn layout() {}' > "$dir/crates/kosmeo/src/lib.rs"
  echo 'echo build' > "$dir/scripts/build.sh"
  # A real link, as npm makes: Git Bash's ln -s copies by default, so on Windows a junction, as npm uses there
  if [ -n "${WINDIR:-}" ]; then
    cmd //c mklink //J "$(cygpath -w "$dir/node_modules/kosmeo")" "$(cygpath -w "$dir/crates/bindings/wasm/pkg")" > /dev/null
  else
    ln -s "$dir/crates/bindings/wasm/pkg" "$dir/node_modules/kosmeo"
  fi
  echo "$dir"
}

expect() { # name, expected exit (0 or 1), text the output must hold (empty for none), tree, mode (optional)
  local out status
  out="$(cd "$4" && bash "$CHECK" ${5:-} 2>&1)"
  status=$?
  if [ "$2" = 0 ] && [ "$status" -ne 0 ]; then echo "FAIL $1: exit $status, expected 0: $out"; failed=1; return; fi
  if [ "$2" = 1 ] && [ "$status" -eq 0 ]; then echo "FAIL $1: exit 0, expected a failure"; failed=1; return; fi
  if [ -n "$3" ] && ! grep -qF "$3" <<< "$out"; then echo "FAIL $1: output lacks '$3': $out"; failed=1; return; fi
  echo "ok    $1"
}

t="$(tree)"; expect "a clean tree passes" 0 "" "$t"
t="$(tree)"; echo 'import x from "../../view/x";' > "$t/crates/kosmeo/src/glue.ts"
expect "an engine file importing from view/ fails, naming the file" 1 "crates/kosmeo/src/glue.ts" "$t"
t="$(tree)"; echo 'npm install kosmeo-view' > "$t/scripts/setup.sh"
expect "a build script naming kosmeo-view fails, naming the file" 1 "scripts/setup.sh" "$t"
t="$(tree)"; for f in ci-local.sh ci-local.ps1 ci-changes.sh check-versions.sh test_ci_changes.sh test_check_versions.sh; do
  echo 'npm run view:build -w kosmeo-view' > "$t/scripts/$f"
done
expect "the repo tooling that drives both sides may name the kit" 0 "" "$t"
t="$(tree)"; echo 'ls ../../view' > "$t/scripts/peek.sh"
expect "a bare ../view without a slash fails" 1 "scripts/peek.sh" "$t"
t="$(tree)"; echo 'cp -r view/dist out' > "$t/scripts/copy.sh"
expect "an unquoted view/ path fails" 1 "scripts/copy.sh" "$t"
t="$(tree)"; printf '%s
' 'see preview/ and overview/x' '// review/notes and src/view/x stay apart' 'let view = 1;' > "$t/crates/kosmeo/src/words.rs"
expect "words that end in view, and a view/ inside another path, pass" 0 "" "$t"
t="$(tree)"; rm -rf "$t/node_modules/kosmeo"; echo 'cp -r view/dist out' > "$t/scripts/copy.sh"
expect "imports alone skips the engine link and still finds a reference" 1 "scripts/copy.sh" "$t" imports
t="$(tree)"; rm -rf "$t/node_modules/kosmeo"
expect "imports alone passes a clean tree without node_modules" 0 "" "$t" imports
t="$(tree)"; rm -rf "$t/node_modules/kosmeo"; mkdir -p "$t/node_modules/kosmeo"
expect "a kosmeo that is not the workspace engine fails" 1 "kosmeo is not the workspace engine" "$t"
t="$(tree)"; rm -rf "$t/node_modules/kosmeo"
expect "a missing kosmeo fails" 1 "kosmeo is not the workspace engine" "$t"
# A node that can't run (missing, or WSL's bash without one) must fail the check, not pass it silently
fake="$base/fake"; mkdir "$fake"; printf '%s\n' '#!/bin/sh' 'exit 3' > "$fake/node"; chmod +x "$fake/node"
t="$(tree)"; PATH="$fake:$PATH" expect "a node that fails fails the check" 1 "could not run node" "$t"
# npm keeps the root link to the workspace and nests a registry copy for the kit when the range stops matching
t="$(tree)"; mkdir -p "$t/view/node_modules/kosmeo"
expect "a registry copy nested under view/node_modules fails" 1 "view/node_modules/kosmeo" "$t"
# Another checkout's engine package ends in the same path; only this tree's counts
t="$(tree)"; o="$(tree)"; rm -rf "$t/node_modules/kosmeo"
if [ -n "${WINDIR:-}" ]; then
  cmd //c mklink //J "$(cygpath -w "$t/node_modules/kosmeo")" "$(cygpath -w "$o/crates/bindings/wasm/pkg")" > /dev/null
else
  ln -s "$o/crates/bindings/wasm/pkg" "$t/node_modules/kosmeo"
fi
expect "another checkout's engine package fails" 1 "kosmeo is not the workspace engine" "$t"

exit $failed
