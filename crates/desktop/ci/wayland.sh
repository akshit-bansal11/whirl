#!/usr/bin/env bash
# Starts the Linux app on a headless sway, drives it with real events and checks its log.
# Run it under `dbus-run-session`:
#   crates/desktop/ci/wayland.sh <dir with the built programs> <dir for the log and screenshots>
set -uo pipefail
bin=$(cd "$1" && pwd)
ci=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)
work=$(mktemp -d)
export HOME=$work/home XDG_CONFIG_HOME=$work/home/config XDG_DATA_HOME=$work/home/data
export XDG_RUNTIME_DIR=$work/run NO_AT_BRIDGE=1
mkdir -p "$HOME" "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"
unset DISPLAY WAYLAND_DISPLAY WHIRL_BACKEND
log=$XDG_DATA_HOME/whirl/logs/whirl.log
config=$XDG_CONFIG_HOME/whirl/config.json
failed=0

# The two lines a person puts in the settings of sway.
cat > "$work/sway.conf" <<CONF
output HEADLESS-1 resolution 1280x800 position 0 0
output HEADLESS-1 bg #205020 solid_color
default_border none
focus_follows_mouse no
xwayland enable
exec sh -c 'echo \$DISPLAY > $work/display'
bindsym --no-repeat Mod4+q exec $bin/whirl --open
bindsym --release Mod4+q exec $bin/whirl --release
CONF
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
  sway -c "$work/sway.conf" > "$out/sway.log" 2>&1 &
for _ in $(seq 60); do
  socket=$(find "$XDG_RUNTIME_DIR" -maxdepth 1 -name 'wayland-*' ! -name '*.lock' | head -1)
  [ -n "$socket" ] && break
  sleep 0.25
done
export WAYLAND_DISPLAY=${socket##*/}
SWAYSOCK=$(find "$XDG_RUNTIME_DIR" -maxdepth 1 -name 'sway-ipc.*.sock' | head -1)
export SWAYSOCK

# A mouse and a keyboard that stay.
mkfifo "$work/pointer"
"$bin/examples/vpointer" < "$work/pointer" &
exec 9> "$work/pointer"
wtype -M shift -m shift -s 900000 &
keyboard=$!
sleep 2

seen() {
  for _ in $(seq 60); do
    [ "$(grep -cF -- "$1" "$log" 2>/dev/null)" -ge "${2:-1}" ] 2>/dev/null && return 0
    sleep 0.25
  done
  return 1
}
count() { grep -cF -- "$1" "$log" 2>/dev/null; }
check() { # <name> <command...>
  local name=$1
  shift
  if "$@"; then echo "PASS $name"; else echo "FAIL $name"; failed=1; fi
}
shot() { grim "$out/$1.png" || echo "no screenshot"; }
where() {
  grep -F 'state session=' "$log" | tail -1 | sed 's/.*at=\[//; s/\].*//' | tr ';' '\n' |
    grep -m1 "^${1:-.*}@" | sed 's/.*@//; s/,/ /'
}
move() {
  echo "move $1 $2" >&9
  sleep 0.1
}
onto() {
  local x y
  read -r x y <<< "$(where "$1")"
  [ -n "${x:-}" ] || return 1
  move $((x - 3)) "$y"
  move "$x" "$y"
}
escape() { wtype -k Escape; }
open() { "$bin/whirl" --open; }
letgo() { "$bin/whirl" --release; }
start() {
  "$bin/whirl" &
  pid=$!
}
stop() {
  kill "$pid" 2> /dev/null
  wait "$pid" 2> /dev/null
}

start
check "starts" seen "ready"
check "on the Wayland backend by itself" seen "backend=wayland"
stop
printf '#!/bin/sh\ntouch %s/opened\n' "$work" > "$work/open.sh"
chmod +x "$work/open.sh"
jq --arg target "$work/open.sh" '.pick = "quick" | .sets[0].slots |=
  ((map(.label?) | index("Snip") // length) as $at | .[$at] =
  {id: "snip", label: "Snip", icon: "Scan", body: {action: {kind: "open", target: $target}}})' \
  "$config" > "$config.new" && mv "$config.new" "$config"
jq '(.sets[0].slots[] | select(.label? == "Folders")) |=
  {id: "type", label: "Type", icon: "Play", body: {action: {kind: "paste", text: "aB äÖ\nü 😀"}}}' \
  "$config" > "$config.new" && mv "$config.new" "$config"
jq '(.sets[0].slots[] | select(.label? == "System")) |=
  {id: "clip", label: "Clip", icon: "Play", body: {action: {kind: "convert", source: "clipboardFiles"}}}' \
  "$config" > "$config.new" && mv "$config.new" "$config"
jq '(.sets[0].slots[] | select(.label? == "Convert")) |=
  {id: "keys", label: "Keys", icon: "Play", body: {action: {kind: "keys", keys: "Ctrl+Shift+T"}}}' \
  "$config" > "$config.new" && mv "$config.new" "$config"
# What passes between the app and sway, kept for a failing run.
WAYLAND_DEBUG=1 "$bin/whirl" 2> "$out/protocol.log" &
pid=$!
check "starts again" seen "ready" 2

# With nothing under the pointer but the background.
echo "== an empty workspace"
move 400 300
open
check "opens at the pointer there" seen "shown pointer=400,300 x=140 y=40 size=520"
check "draws there too" seen "painted session=1"
escape
check "and closes" seen "close reason=esc"
letgo
sleep 1
foot > "$out/foot.log" 2>&1 &
window=$!
sleep 2
focused() { swaymsg -t get_tree | jq -e ".. | select(.focused? == true and .app_id? == \"foot\")" > /dev/null; }
check "a window is in front" focused

echo "== opens at the pointer, Escape closes"
move 400 300
open
check "opens at the pointer" seen "shown pointer=400,300 x=140 y=40 size=520" 2
check "draws" seen "painted session=2"
sleep 0.5
shot wayland-open
escape
check "Escape closes" seen "close reason=esc" 2
letgo
sleep 1
shot wayland-closed
check "the keyboard is back at the window" focused

echo "== inside the screen at its corner"
move 1275 795
open
check "stays on the screen" seen "x=760 y=280 size=520"
check "draws there" seen "painted session=3"
sleep 0.5
shot wayland-corner
escape
check "Escape closes it" seen "close reason=esc" 3
letgo
sleep 1

echo "== letting go over a slice runs it"
move 400 300
open
check "opens" seen "painted session=4"
sleep 0.5
check "the slice is there" onto Snip
sleep 0.5
shot wayland-hover
letgo
check "a slice runs on release" seen "run kind=open"
sleep 2
check "it opened the script" test -f "$work/opened"

echo "== Quick mode by the keys bound in sway"
rm_opened() { mv "$work/opened" "$work/opened.first"; }
rm_opened
move 400 300
wtype -M logo -P q -s 4000 -p q -m logo &
typing=$!
check "the bound key opens it" seen "painted session=5"
sleep 0.5
check "the slice is there again" onto Snip
wait "$typing"
check "letting the key go runs it" seen "run kind=open" 2
sleep 2
check "it opened the script again" test -f "$work/opened"

echo "== a release before the wheel is painted still counts"
sleep 1.2
before=$(count "let go")
open &
letgo &
check "the tap is let go" seen "let go" $((before + 1))
sleep 1
escape
sleep 1

echo "== a press beside the wheel closes it"
move 400 300
open
check "opens once more" seen "painted session=7"
sleep 0.5
move 1100 700
echo down >&9
echo up >&9
check "closed by the press" seen "close reason=blur"
letgo
sleep 1

echo "== 20 opens and closes"
move 400 300
usage() {
  rss=$(awk '/^VmRSS/ {print $2}' "/proc/$pid/status")
  fds=$(find "/proc/$pid/fd" -mindepth 1 | wc -l)
}
round() {
  local before
  before=$(count "close reason=esc")
  open
  seen "painted session=" $((${1} + 7)) || return 1
  sleep 0.2
  escape
  seen "close reason=esc" $((before + 1)) || return 1
  letgo
  sleep 0.2
}
for i in 1 2 3 4 5; do round "$i" || check "warm-up round $i" false; done
sleep 3
usage
rss_before=$rss fds_before=$fds
for i in $(seq 6 25); do round "$i" || check "round $i" false; done
sleep 3
usage
echo "before rss=${rss_before}kB fds=$fds_before after rss=${rss}kB fds=$fds"
check "no file handle is left open" test "$fds" -le "$fds_before"
check "memory does not grow" test "$rss" -le $((rss_before + 2048))

echo "== idle"
awk '/^VmRSS/ {printf "idle rss MB=%.1f\n", $2/1024}' "/proc/$pid/status"
awk '/^Private_(Clean|Dirty)/ {kb += $2} END {printf "idle private MB=%.1f\n", kb/1024}' "/proc/$pid/smaps_rollup"
grep -F -e 'painted session=' -e 'warmed ms=' "$log"
check "still running" kill -0 "$pid"

swaymsg "[app_id=foot] kill" > /dev/null
sleep 1
typing=keyboard
. "$ci/wayland-files.sh"
. "$ci/wayland-typing.sh"

echo "== the settings, by XWayland"
# The one that runs has no X display, and a second start would only reach it.
stop
start
before=$(count "ready")
check "starts without an X display" seen "ready" $((before + 1))
"$bin/whirl"
check "says what is missing" seen "needs XWayland"
escape
stop
export DISPLAY=$(cat "$work/display")
start
check "starts with one" seen "ready" $((before + 2))
"$bin/whirl"
echo "display $DISPLAY"; pgrep -a Xwayland
check "the settings open" seen "settings open ms="
grep -E "settings (display|window|failed|open)|no X display" "$log" | tail -6; grep -i xwayland "$out/sway.log" | head; ls -l /tmp/.X11-unix
sleep 1
shot wayland-settings
stop
unset DISPLAY
start
sleep 2

echo "== scale 1.5"
swaymsg output HEADLESS-1 scale 1.5
sleep 2
# The pointer is said in pixels of the screen; the app has units of 2/3 of them.
move 600 450
open
check "opens at the pointer when scaled" seen "shown pointer=400,300 x=140 y=13 size=520"
sleep 1
shot wayland-scaled
escape
letgo
stop

cp "$log" "$out/wayland.log"
kill "$keyboard" "$window" 2> /dev/null
swaymsg exit > /dev/null 2>&1
[ "$failed" = 0 ] || { echo "::group::protocol"; head -c 40000 "$out/protocol.log"; echo "::endgroup::"; }
echo "::group::log"
cat "$log"
echo "::endgroup::"
exit $failed
