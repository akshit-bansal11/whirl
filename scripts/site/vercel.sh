#!/usr/bin/env bash
# The host's build of the site into site/out/: the newest release, the wheel, the pages.
set -euo pipefail
cd "$(dirname "$0")/../.."

# Fails the build when GitHub does not answer, such as 403 or 429 at its request limit: the page
# must never say that no release is out.
release=$(mktemp)
curl -fsS --retry 5 --retry-all-errors --retry-delay 5 --max-time 30 -o "$release" \
  https://api.github.com/repos/akshit-bansal11/whirl/releases/latest

bash scripts/site/wasm.sh
RELEASE_JSON="$release" node site/build.mjs
