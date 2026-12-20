#!/usr/bin/env bash
# Which side a release tag publishes, after checking the versions agree with it:
#   vX.Y.0       a minor: everything; Cargo.toml, pyproject.toml, both package.json files at X.Y.0 and the kit's
#                kosmeo range exactly ~X.Y.0
#   vX.Y.Z       an engine patch: the engine's three at X.Y.Z, the kit on X.Y
#   view-vX.Y.Z  a kit patch (Z above 0; a minor ships on vX.Y.0): the kit at X.Y.Z and its kosmeo range ~X.Y.W, the
#                engine patch it needs (W at most Z), the engine on X.Y, and npm already holding a kosmeo that range reaches
# Each jsr.json must hold its package.json's version (scripts/check_jsr.py checks its exports against the built
# package). Any other tag, prereleases included, is refused. Prints engine=true|false and view=true|false for $GITHUB_OUTPUT; errors go to stderr.
# Usage: check-versions.sh TAG [ROOT]. KOSMEO_NPM replaces the npm command (tests).
set -uo pipefail
tag="$1"
root="${2:-$(cd "$(dirname "$0")/.." && pwd)}"
npm="${KOSMEO_NPM:-npm}"

if ! [[ "$tag" =~ ^(view-)?v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "::error::$tag is not a release tag (vX.Y.Z or view-vX.Y.Z, no prerelease suffix)" >&2
  exit 1
fi

field() { grep "$2" "$root/$1" | head -1 | sed 's/.*"\(.*\)".*/\1/'; }
cargo=$(field Cargo.toml '^version')
pyproject=$(field crates/bindings/python/pyproject.toml '^version')
wasm=$(field crates/bindings/wasm/package.json '"version"')
view=$(field view/package.json '"version"')
range=$(field view/package.json '"kosmeo"')
wasm_jsr=$(field crates/bindings/wasm/jsr.json '"version"')
view_jsr=$(field view/jsr.json '"version"')

errors=()
need() { # file, found, wanted
  [ "$2" = "$3" ] || errors+=("$1 is $2, the tag $tag wants $3")
}
minor() { echo "${1%.*}"; }
# JSR publishes the same versions as npm: each jsr.json is held to its package.json, whatever the tag
[ "$wasm_jsr" = "$wasm" ] || errors+=("crates/bindings/wasm/jsr.json is $wasm_jsr, its package.json $wasm")
[ "$view_jsr" = "$view" ] || errors+=("view/jsr.json is $view_jsr, its package.json $view")

case "$tag" in
  view-v*.*.0)
    errors+=("$tag is a kit minor; a minor ships with the engine on ${tag#view-}")
    ;;
  view-v*)
    version="${tag#view-v}"
    need view/package.json "$view" "$version"
    need Cargo.toml "$(minor "$cargo")" "$(minor "$version")"
    # The kit's worker runs the app's installed engine, so a kit patch may ask for the engine patch it needs
    if ! [[ "$range" =~ ^~([0-9]+\.[0-9]+)\.([0-9]+)$ ]] || [ "${BASH_REMATCH[1]}" != "$(minor "$version")" ] ||
      [ "${BASH_REMATCH[2]}" -gt "${version##*.}" ]; then
      errors+=("view/package.json's kosmeo range is $range, the tag $tag wants ~$(minor "$version").W with W at most ${version##*.}")
    fi
    # shellcheck disable=SC2086 # KOSMEO_NPM may carry arguments
    [ -n "$($npm view "kosmeo@$range" version 2> /dev/null)" ] ||
      errors+=("npm holds no kosmeo@$range, so kosmeo-view $version could not install")
    engine=false publish_view=true
    ;;
  v*.*.0)
    version="${tag#v}"
    need Cargo.toml "$cargo" "$version"
    need crates/bindings/python/pyproject.toml "$pyproject" "$version"
    need crates/bindings/wasm/package.json "$wasm" "$version"
    need view/package.json "$view" "$version"
    need "view/package.json's kosmeo range" "$range" "~$version"
    engine=true publish_view=true
    ;;
  *)
    version="${tag#v}"
    need Cargo.toml "$cargo" "$version"
    need crates/bindings/python/pyproject.toml "$pyproject" "$version"
    need crates/bindings/wasm/package.json "$wasm" "$version"
    need view/package.json "$(minor "$view")" "$(minor "$version")"
    engine=true publish_view=false
    ;;
esac

if [ ${#errors[@]} -gt 0 ]; then
  for error in "${errors[@]}"; do echo "::error::$error" >&2; done
  exit 1
fi
echo "engine=$engine"
echo "view=$publish_view"
