#!/usr/bin/env bash
# Starts the macOS app on a runner, drives it with real events and checks its log.
#   crates/desktop/ci/drive.sh <dir with the built programs> <dir for the log and screenshots>
set -uo pipefail
bin=$(cd "$1" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)
work=$(mktemp -d)
app=$work/Whirl.app
poke=$bin/examples/poke
log="$HOME/Library/Application Support/Whirl/logs/whirl.log"
opt=524288
failed=0

# APP: a bundle made elsewhere, driven as it is.
if [ -n "${APP:-}" ]; then
  app=$APP
else
mkdir -p "$app/Contents/MacOS"
cp "$bin/whirl" "$bin/whirl-convert" "$app/Contents/MacOS/"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>whirl</string>
<key>CFBundleIdentifier</key><string>io.github.akshit-bansal11.whirl</string>
<key>CFBundleName</key><string>Whirl</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>LSUIElement</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$app"
fi

# Waits up to 15 s for the log to hold the text $1 (a fixed string) at least $2 times.
seen() {
  for _ in $(seq 60); do
    [ "$(grep -cF -- "$1" "$log" 2>/dev/null)" -ge "${2:-1}" ] 2>/dev/null && return 0
    sleep 0.25
  done
  return 1
}
check() { # <name> <command...>
  local name=$1
  shift
  if "$@"; then echo "PASS $name"; else echo "FAIL $name"; failed=1; fi
}
shot() { screencapture -x "$out/$1.png" || echo "no screenshot"; }
# Where the item $1 is on screen, from the last state line. With no name, the first item.
where() {
  grep -F 'state session=' "$log" | tail -1 | sed 's/.*at=\[//; s/\].*//' | tr ';' '\n' |
    grep -m1 "^${1:-.*}@" | sed 's/.*@//; s/,/ /'
}
hold() { "$poke" kd:58:$opt kd:12:$opt; }
letgo() { "$poke" ku:12:$opt ku:58:0; }

sw_vers
otool -l "$bin/whirl" | grep -A4 LC_BUILD_VERSION
uname -m
# A first start writes the default settings. The Snip slice, which macOS has none of, becomes
# one that opens an app.
open -n "$app"
check "starts" seen "ready"
sleep 1
pkill -f 'Whirl.app/Contents/MacOS/whirl$'
sleep 2
config="$HOME/Library/Application Support/Whirl/config.json"
perl -0pi -e 's#"kind": "snip"#"kind": "open", "target": "/System/Applications/Calculator.app"#' "$config"
check "settings changed" grep -q Calculator.app "$config"
open -n "$app"
check "starts again" seen "ready" 2
pid=$(pgrep -f 'Whirl.app/Contents/MacOS/whirl$' | head -1)
sleep 3

echo "== opens at the pointer, Escape closes"
"$poke" move:400:300
hold
check "opens at the pointer" seen "shown pointer=400,300 x=140 y=40 size=520"
check "draws" seen "painted session=1"
sleep 1
shot open
"$poke" tap:53:$opt sleep:300
check "Escape closes" seen "close reason=esc"
letgo
sleep 1

echo "== Quick mode: letting go runs the slice under the pointer"
"$poke" move:400:300
hold
check "opens again" seen "painted session=2"
sleep 0.5
read -r x y <<< "$(where Snip)"
"$poke" "move:$((x - 3)):$y" "move:$x:$y" sleep:400
shot quick
letgo
check "a slice runs on release" seen "run kind=open"
sleep 3
check "it opened the app" pgrep -x Calculator
shot opened
killall Calculator 2>/dev/null
sleep 1

echo "== one running copy"
"$app/Contents/MacOS/whirl" &
second=$!
sleep 3
check "a second start leaves" bash -c "! kill -0 $second 2>/dev/null"
kill "$second" 2>/dev/null
check "and says so" seen "already running"

echo "== a file dropped on a slice converts"
drop=$work/drop
mkdir -p "$drop"
printf 'name,count\none,1\ntwo,2\n' > "$drop/table.csv"
"$poke" source "$drop/table.csv" "$work/source.at" 40 &
source_pid=$!
for _ in $(seq 40); do [ -f "$work/source.at" ] && break; sleep 0.25; done
sleep 1
read -r sx sy < "$work/source.at"
"$poke" "move:$sx:$sy" sleep:300 "down:$sx:$sy" sleep:400 "drag:$((sx + 15)):$sy" sleep:200 \
  "drag:$((sx + 100)):$sy" drag:600:300 sleep:600
"$poke" kd:58:$opt kd:12:$opt sleep:800 drag:606:306 drag:600:300 sleep:800
check "opens during a drag" seen "open mode=drag"
check "takes the file" seen "drag enter files=1"
check "offers formats" seen "menu pages="
sleep 1
read -r x y <<< "$(where JSON)"
[ -n "${x:-}" ] || read -r x y <<< "$(where)"
"$poke" "drag:$((x - 3)):$y" "drag:$x:$y" sleep:500
shot drop
letgo
"$poke" sleep:300 "up:$x:$y"
check "gets the drop" seen "drag drop files=1"
check "converts" seen "convert done converted=1 failed=0"
sleep 1
shot converted
ls -l "$drop"
check "wrote a file beside it" bash -c "[ \$(ls '$drop' | wc -l) -ge 2 ]"
# The wheel closed by itself; Command+Z in the next one takes the conversion back.
"$poke" sleep:4000 move:400:300
hold
sleep 1
"$poke" tap:6:$((opt + 1048576)) sleep:2000
check "Command+Z undoes" bash -c "[ \$(ls '$drop' | wc -l) -eq 1 ]"
"$poke" tap:53:$opt sleep:300
letgo
kill "$source_pid" 2>/dev/null
"$poke" tap:53:0 sleep:6000

echo "== idle"
sleep 5
ps -o rss= -p "$pid" | awk '{printf "idle rss MB=%.1f\n", $1/1024}'
footprint -p "$pid" 2>/dev/null | grep -i -m3 'footprint'
grep -F -e 'painted session=' -e 'warmed ms=' "$log"
check "still running" kill -0 "$pid"
kill "$pid" 2>/dev/null

cp "$log" "$out/whirl.log"
echo "::group::log"
cat "$log"
echo "::endgroup::"
exit $failed
