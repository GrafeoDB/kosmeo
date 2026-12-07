#!/usr/bin/env bash
# The kit's Playwright tests. The screenshot baselines are Linux renders, so on Linux (CI) Playwright runs directly,
# and elsewhere in Playwright's Linux image through Docker. Extra arguments go to `playwright test`
# (--update-snapshots to rewrite the baselines). Needs the engine built first (npm run engine at the root).
set -euo pipefail
VIEW="$(cd "$(dirname "$0")/.." && pwd)"
ROOT="$(cd "$VIEW/.." && pwd)"

if [ "$(uname -s)" = "Linux" ]; then
  cd "$VIEW"
  exec npx playwright test "$@"
fi

IMAGE="mcr.microsoft.com/playwright:v1.65.1-noble"
mount="$ROOT"
command -v cygpath > /dev/null && mount="$(cygpath -w "$ROOT")"
# The host's node_modules hold the host's native binaries: the container installs its own into volumes of its own
MSYS_NO_PATHCONV=1 docker run --rm --ipc=host \
  -v "$mount:/work" -v /work/node_modules -v /work/view/node_modules \
  -w /work "$IMAGE" \
  bash -c 'npm ci --no-audit --no-fund > /dev/null && cd view && npx playwright test "$@"' bash "$@"
