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
pristine=$work/first.json
cp "$config" "$pristine"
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
check "and the running copy is asked for its settings" seen "settings asked"
check "which lists apps" seen "settings apps="
grep -F "settings apps=" "$log"
# The wheel that says there is no window yet.
sleep 1
"$poke" tap:53:0 sleep:6000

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


# Actions, one at a time: the Snip slice of the first settings stands for each.
kill_app() {
  pkill -f 'Whirl.app/Contents/MacOS/whirl' 2>/dev/null
  sleep 2
}
have() { local n; n=$(grep -cF -- "$1" "$log" 2>/dev/null); echo "${n:-0}"; }
# Waits for one more line with $1 than the $2 there were.
more() { seen "$1" $(($2 + 1)); }
use() { # <action as json>: writes the settings; the app is not running
  A="$1" perl -0pe 's#\{\s*"kind": "snip"\s*\}#$ENV{A}#' "$pristine" >"$config"
}
document() {
  killall TextEdit 2>/dev/null
  sleep 1
  printf '%s' "${1:-}" >"$work/doc.txt"
  open -a TextEdit "$work/doc.txt"
  sleep 4
}
# Started by this shell, the app has the shell's Accessibility; started by `open`, none. A document
# is in front, as some program is for a person; its text is $1.
start_trusted() {
  local ready
  document "${1:-}"
  ready=$(have ready)
  "$app/Contents/MacOS/whirl" &
  more ready "$ready"
  sleep 2
}
run_slice() { # <label>: opens the wheel, points at the item, lets go
  local painted
  painted=$(have 'painted session=')
  "$poke" move:400:300
  hold
  more 'painted session=' "$painted"
  sleep 0.5
  read -r x y <<<"$(where "$1")"
  "$poke" "move:$((x - 3)):$y" "move:$x:$y" sleep:400
  letgo
  sleep 2
}

echo "== start at login, on and off, read back from the system"
kill_app
told=$(have 'settings apps=')
WHIRL_E2E_AUTOSTART=on "$app/Contents/MacOS/whirl" --settings &
check "is turned on" more 'settings apps=' "$told"
grep -F -e 'settings apps=' -e 'autostart not changed' "$log" | tail -2
check "and the system says so" bash -c "grep -F 'settings apps=' '$log' | tail -1 | grep -q 'autostart=true'"
kill_app
told=$(have 'settings apps=')
WHIRL_E2E_AUTOSTART=off "$app/Contents/MacOS/whirl" --settings &
check "is turned off" more 'settings apps=' "$told"
check "and the system says so too" bash -c "grep -F 'settings apps=' '$log' | tail -1 | grep -q 'autostart=false'"

echo "== an app wheel, by the name of the program in front"
kill_app
jq '.apps = [{exe: "textedit", set: (.sets[0] | .id = "apptest" | .name = "textedit")}]' "$pristine" >"$config"
start_trusted
kinds=$(have 'context kind=app')
"$poke" move:400:300
hold
check "its app wheel opens" more 'context kind=app' "$kinds"
"$poke" tap:53:$opt sleep:300
letgo

echo "== typed command"
kill_app
use '{"kind":"run","command":"touch '"$work"'/ran"}'
start_trusted
check "has Accessibility" seen "accessibility trusted=true"
run_slice Snip
check "runs a typed command" test -f "$work/ran"

echo "== paste into the app in front, clipboard given back"
kill_app
use '{"kind":"paste","text":"whirlpaste"}'
start_trusted
printf 'keepme' | pbcopy
run_slice Snip
shot pasted
check "gives the clipboard back" test "$(pbpaste)" = keepme
# Select all and copy, to see what the document holds.
"$poke" tap:0:1048576 tap:8:1048576 sleep:500
typed=$(pbpaste)
echo "document: $typed"
check "pastes" test "$typed" = whirlpaste

echo "== keys, then selected text"
kill_app
use '{"kind":"keys","keys":"Win+A"}'
start_trusted whirlpaste
run_slice Snip
texts=$(have 'context kind=text')
"$poke" move:400:300
hold
check "selected text gets the text wheel" more 'context kind=text' "$texts"
sleep 1
shot text-wheel
read -r x y <<<"$(where Copy)"
"$poke" "move:$((x - 3)):$y" "move:$x:$y" sleep:400
letgo
sleep 2
check "copies what the keys selected" test "$(pbpaste)" = whirlpaste

echo "== window titles"
kill_app
start_trusted
"$poke" move:400:300
hold
sleep 1
read -r x y <<<"$(where Windows)"
"$poke" "move:$((x - 3)):$y" "move:$x:$y" sleep:1200
shot windows
"$poke" tap:53:$opt sleep:300
letgo
grep -F 'windows=' "$log" | tail -1
check "lists windows with titles" bash -c "grep -F 'windows=' '$log' | tail -1 | grep -qv 'titled=0'"
sleep 1

echo "== no paste into a password field"
# While a password field has the keyboard the shortcut does not arrive and its keys read as let go,
# so a wheel that stays is opened first, and the field takes the keyboard while it is open.
kill_app
use '{"kind":"paste","text":"whirlpaste"}'
perl -0pi -e 's#("hotkey":\s*"[^"]*",)#$1 "pick": "manual",#' "$config"
start_trusted
"$poke" secure "$work/secret" 40 &
secure_pid=$!
sleep 6
refused=$(have 'not typed: password field')
painted=$(have 'painted session=')
"$poke" move:400:300
hold
more 'painted session=' "$painted"
letgo
sleep 8
read -r x y <<<"$(where Snip)"
"$poke" "move:$((x - 3)):$y" "move:$x:$y" sleep:400 "down:$x:$y" "up:$x:$y"
letgo
sleep 2
shot password
check "refuses a password field" more 'not typed: password field' "$refused"
check "typed nothing" test ! -s "$work/secret"
kill "$secure_pid" 2>/dev/null

echo "== snip and the file picker"
kill_app
cp "$pristine" "$config"
start_trusted
run_slice Snip
check "starts the screenshot tool" pgrep -f 'Screenshot.app|screencaptureui'
shot snip
"$poke" tap:53:0 sleep:500
killall Screenshot screencaptureui 2>/dev/null
kill_app
use '{"kind":"convert","source":"pick"}'
start_trusted
run_slice Snip
sleep 2
shot picker
"$poke" tap:53:0 sleep:1500
check "the picker opens and can be cancelled" seen "picker files=0"

echo "== without Accessibility"
kill_app
use '{"kind":"paste","text":"whirlpaste"}'
document
untrusted=$(have 'accessibility trusted=false')
open -n "$app"
check "starts without the permission" more 'accessibility trusted=false' "$untrusted"
sleep 2
run_slice Snip
check "asks when first needed" seen "accessibility asked"
check "and fails" seen "run failed kind=paste"
sleep 2
shot no-access
# The system's window is left alone, so its button can be pressed.
seeing=$("$poke" over universalAccessAuthWarn)
echo "first time: $seeing"
check "the system's window is uncovered" test "$seeing" = "found=true shown=0 covering=0"
failures=$(have 'run failed kind=paste')
run_slice Snip
check "fails again" more 'run failed kind=paste' "$failures"
seeing=$("$poke" over universalAccessAuthWarn)
echo "second time: $seeing"
shot no-access-again
check "then says why in the wheel" grep -qv ' shown=0 ' <<<"$seeing"
killall TextEdit 2>/dev/null
kill_app

cp "$log" "$out/whirl.log"
echo "::group::log"
cat "$log"
echo "::endgroup::"
exit $failed
