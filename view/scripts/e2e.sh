#!/usr/bin/env bash
# The kit's Playwright tests, always in Playwright's Linux image: on a developer's machine and on CI's runner alike they
# run in that container through Docker, so every screenshot baseline is written and checked by the same Chromium and
# fonts. Inside the image (its browsers are in /ms-playwright) they run directly. Extra arguments go to
# `playwright test` (--update-snapshots to rewrite the baselines). Needs the engine built first
# (npm run engine:fresh at the root, which builds only when the engine changed).
set -euo pipefail
VIEW="$(cd "$(dirname "$0")/.." && pwd)"
ROOT="$(cd "$VIEW/.." && pwd)"

if [ -d /ms-playwright ]; then
  cd "$VIEW"
  exec npx playwright test "$@"
fi

# The version @playwright/test pins in package.json
IMAGE="mcr.microsoft.com/playwright:v1.65.1-noble"
mount="$ROOT"
command -v cygpath > /dev/null && mount="$(cygpath -w "$ROOT")"
# The host's node_modules hold the host's native binaries: the container installs its own into volumes of its own.
# CI is passed on, so the config forbids test.only there
MSYS_NO_PATHCONV=1 docker run --rm --ipc=host -e CI \
  -v "$mount:/work" -v /work/node_modules -v /work/view/node_modules \
  -w /work "$IMAGE" \
  bash -c 'npm ci --no-audit --no-fund > /dev/null && cd view && npx playwright test "$@"' bash "$@"
