#!/usr/bin/env bash
# Screenshots the built settings page in the runner's Edge, with e2e/settings-stub.js as its backend.
set -euo pipefail
site=$(mktemp -d)
cp -r dist/. "$site"
cp e2e/settings-stub.js "$site"
sed -i 's#<head>#<head><script src="/settings-stub.js"></script>#' "$site/settings.html"
python -m http.server 8123 --bind 127.0.0.1 --directory "$(cygpath -w "$site")" &
server=$!
trap 'kill "$server"' EXIT
curl --silent --retry 20 --retry-connrefused --retry-delay 1 -o /dev/null http://127.0.0.1:8123/settings.html

edge="/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe"
mkdir -p e2e/out
for size in 960x640 760x520; do
  for tab in wheels general; do
    out="$(cygpath -w "$PWD/e2e/out")\\settings-$tab-$size.png"
    "$edge" --headless=new --disable-gpu --force-device-scale-factor=1 \
      --window-size="${size/x/,}" --virtual-time-budget=5000 --screenshot="$out" \
      "http://127.0.0.1:8123/settings.html#$tab"
    test -s "e2e/out/settings-$tab-$size.png"
  done
done
