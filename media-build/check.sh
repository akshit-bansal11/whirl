#!/usr/bin/env bash
# Asks the finished program what it can open, and under which licence it is.
#   media-build/check.sh <whirl-media.exe> [wine]
# No reader that opens other files, no device, no protocol but local files and pipes.
set -euo pipefail
exe=$1
ask() { ${2:-} "$exe" -hide_banner "$1" 2>/dev/null | tr -d '\r'; }
wine=${2:-}
demuxers=$(ask -demuxers "$wine" | awk 'on { print $2 } /---/ { on = 1 }' | tr ',' '\n')
devices=$(ask -devices "$wine" | awk 'on { print $2 } /---/ { on = 1 }')
protocols=$(ask -protocols "$wine" | sed -n 's/^  //p' | sort -u)
version=$(ask -version "$wine")
licence=$(ask -L "$wine")
# An empty answer would prove nothing.
grep -qx matroska <<<"$demuxers"
grep -qx file <<<"$protocols"
grep -q '^configuration: ' <<<"$version"
if grep -xE 'concat|concatf|hls|dash|imf|sdp|rtsp|tee|lavfi' <<<"$demuxers"; then exit 1; fi
if [ -n "$devices" ]; then echo "devices: $devices"; exit 1; fi
if grep -vxE 'file|pipe' <<<"$protocols"; then exit 1; fi
if grep -E -- '--enable-(gpl|nonfree|version3)' <<<"$version"; then exit 1; fi
grep -q 'GNU Lesser General Public' <<<"$licence"
grep -q 'version 2.1 of the License' <<<"$licence"
echo "whirl-media.exe: demuxers, devices, protocols and licence are as they should be."
