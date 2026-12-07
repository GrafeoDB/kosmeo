#!/usr/bin/env bash
# The one-way rule between the engine and the kit: nothing under crates/ or scripts/ (the repo tooling below aside)
# reaches into view/ or names kosmeo-view, and the kit's `kosmeo` resolves to the workspace engine
# (crates/bindings/wasm/pkg), never to a registry copy. Run from the repository root; `imports` runs the first half
# alone, which needs no `npm install`. Usage: check-view-boundary.sh [imports]
set -u
status=0

# The repo tooling that drives both sides (CI flags, local CI, release versions) names the kit by design; every
# other script, a new one included, is held to the rule
tooling=(check-view-boundary.sh test_check_view_boundary.sh ci-local.sh ci-local.ps1 ci-changes.sh test_ci_changes.sh
  check-versions.sh test_check_versions.sh)
# ../view in any depth, a view/ path starting a word (quoted or not; not preview/ or src/view/), the package name
hits="$(grep -rnIE '(\.\./)+view\b|(^|[^[:alnum:]_./-])view/|kosmeo-view' crates scripts \
  "${tooling[@]/#/--exclude=}" --exclude-dir=pkg --exclude-dir=target --exclude-dir=node_modules --exclude-dir=.venv \
  2>&1)"
case $? in # grep: 0 found, 1 none, anything else an error, which must not read as clean
  0) ;;
  1) hits="" ;;
  *) hits="grep failed: $hits" ;;
esac
if [ -n "$hits" ]; then
  echo "The engine must not depend on the kit (view/, kosmeo-view):"
  echo "$hits"
  status=1
fi
[ "${1:-}" = imports ] && exit $status

# Every copy the kit could import: the root link, and the registry copy npm nests under view/ when the kit's range
# stops matching the workspace engine. Each must be this tree's engine package, compared as full real paths.
problems="$(node -e '
  const fs = require("fs");
  const real = (p) => { try { return fs.realpathSync(p) } catch { return "" } };
  const engine = real("crates/bindings/wasm/pkg");
  const root = real("node_modules/kosmeo");
  if (!engine || root !== engine) console.log(`node_modules/kosmeo resolves to ${root || "nothing"}`);
  if (fs.existsSync("view/node_modules/kosmeo") && real("view/node_modules/kosmeo") !== engine)
    console.log(`view/node_modules/kosmeo is a separate copy (the kit range no longer matches the engine version?)`);
' 2>&1)" || problems="could not run node: ${problems:-no output}"
if [ -n "$problems" ]; then
  echo "kosmeo is not the workspace engine; build it (npm run engine), then npm install:"
  echo "$problems"
  status=1
fi

exit $status
