#!/usr/bin/env bash
# Installs the .dmg as a person does, then starts the app, opens the wheel, converts and quits.
#   scripts/mac/check.sh <dmg> <the `poke` program>
# For a runner: it copies into /Applications and takes the pointer and the keyboard.
set -uo pipefail
dmg=$1
poke=$2
app=/Applications/Whirl.app
bin=$app/Contents/MacOS
log="$HOME/Library/Application Support/Whirl/logs/whirl.log"
work=$(mktemp -d)
failed=0
opt=524288

check() { # <name> <command...>
  local name=$1
  shift
  if "$@"; then echo "PASS $name"; else echo "FAIL $name"; failed=1; fi
}
# Waits up to 15 s for the log to hold the text $1.
seen() {
  for _ in $(seq 60); do
    grep -qF -- "$1" "$log" 2>/dev/null && return 0
    sleep 0.25
  done
  return 1
}
running() { pgrep -f "$bin/" > /dev/null; }

[ ! -e "$app" ] || { echo "$app exists"; exit 1; }
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$work/dmg" "$dmg" || exit 1
check "the .dmg links to Applications" test "$(readlink "$work/dmg/Applications")" = /Applications
ditto "$work/dmg/Whirl.app" "$app" || exit 1
hdiutil detach -quiet "$work/dmg"

check "the signature holds" codesign --verify --deep --strict --verbose=2 "$app"
for program in whirl whirl-convert whirl-media; do
  check "$program has both processors" lipo "$bin/$program" -verify_arch arm64 x86_64
  check "$program starts on macOS 11" test "$(vtool -show-build "$bin/$program" | grep -cE 'minos 11\.0$')" = 2
  check "$program has the hardened runtime" bash -c "codesign -dv '$bin/$program' 2>&1 | grep -q 'flags=.*runtime'"
done

open -n "$app"
check "starts" seen "ready"
sleep 3
"$poke" move:400:300 kd:58:$opt kd:12:$opt
check "the shortcut opens the wheel" seen "painted session=1"
sleep 1
screencapture -x "$work/open.png" || true
"$poke" tap:53:$opt sleep:300
check "Escape closes it" seen "close reason=esc"
"$poke" ku:12:$opt ku:58:0

# The installed converter and encoder, under the hardened runtime.
python3 -I - "$work/tone.wav" <<'PY'
import sys, wave

with wave.open(sys.argv[1], "wb") as out:
    out.setnchannels(1)
    out.setsampwidth(2)
    out.setframerate(44100)
    out.writeframes(bytes(range(256)) * 344)
PY
mkdir "$work/out"
echo '{}' | "$bin/whirl-convert" run --to mp3 --out "$work/out" -- "$work/tone.wav"
check "converts a sound to MP3" test -n "$(find "$work/out" -name '*.mp3' -size +1k)"
check "encodes H.264 by VideoToolbox" "$bin/whirl-media" -hide_banner -loglevel error \
  -filter_complex 'testsrc2=s=640x360:r=30:d=1[v]' -map '[v]' -c:v h264_videotoolbox -allow_sw 1 "$work/out/test.mp4"

perl -e 'alarm 20; exec @ARGV' osascript -e 'tell application id "io.github.akshit-bansal11.whirl" to quit'
for _ in $(seq 40); do running || break; sleep 0.25; done
check "quits and leaves no process" bash -c "! pgrep -fl '$bin/'"

echo "== sizes"
echo ".dmg: $(stat -f %z "$dmg") bytes"
echo "installed: $(find "$app" -type f -exec stat -f %z {} + | awk '{s += $1} END {print s}') bytes"
find "$app" -type f -exec stat -f '  %z %N' {} +

pkill -f "$bin/" 2>/dev/null
cat "$log"
exit $failed
