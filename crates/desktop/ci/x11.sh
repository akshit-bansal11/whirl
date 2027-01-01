#!/usr/bin/env bash
# Starts the Linux app on an X screen of its own, drives it with real events and checks its log.
# Run it under `dbus-run-session`:
#   crates/desktop/ci/x11.sh <dir with the built programs> <dir for the log and screenshots>
set -uo pipefail
bin=$(cd "$1" && pwd)
ci=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)
work=$(mktemp -d)
export HOME=$work/home XDG_CONFIG_HOME=$work/home/config XDG_DATA_HOME=$work/home/data
# Stands in for the terminal, and writes down what it was asked to run.
mkdir -p "$work/bin"
printf '#!/bin/sh\nprintf "%%s\\n" "$@" > %s/terminal\n' "$work" > "$work/bin/xdg-terminal-exec"
chmod +x "$work/bin/xdg-terminal-exec"
export PATH="$work/bin:$PATH"
mkdir -p "$HOME"
log=$XDG_DATA_HOME/whirl/logs/whirl.log
config=$XDG_CONFIG_HOME/whirl/config.json
failed=0
export DISPLAY=:99 NO_AT_BRIDGE=1

Xvfb :99 -noreset -screen 0 1280x800x24 +extension Composite +extension RANDR > "$out/xvfb.log" 2>&1 &
sleep 2
# hsetroot, unlike xsetroot, is seen by the compositor too.
hsetroot -solid '#205020'
openbox > /dev/null 2>&1 &
sleep 1
picom --backend xrender --config /dev/null > /dev/null 2>&1 &
compositor=$!
sleep 2
xset r rate 250 30

# Waits up to 15 s for the log to hold the text $1 (a fixed string) at least $2 times.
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
shot() { import -window root "$out/$1.png" || echo "no screenshot"; }
# Where the item $1 is on screen, from the last state line. With no name, the first item.
where() {
  grep -F 'state session=' "$log" | tail -1 | sed 's/.*at=\[//; s/\].*//' | tr ';' '\n' |
    grep -m1 "^${1:-.*}@" | sed 's/.*@//; s/,/ /'
}
hold() { xdotool keydown alt keydown q; }
letgo() { xdotool keyup q keyup alt; }
tap() { hold; sleep 0.1; letgo; }
# `--`: a number below zero is not an option.
move() { xdotool mousemove -- "$1" "$2"; }
# Onto the item $1 of the wheel, from just beside it. Fails when the wheel has no such item.
onto() {
  local x y
  read -r x y <<< "$(where "$1")"
  [ -n "${x:-}" ] || return 1
  move $((x - 3)) "$y"
  move "$x" "$y"
}
start() {
  "$bin/whirl" &
  pid=$!
}
stop() {
  kill "$pid" 2> /dev/null
  wait "$pid" 2> /dev/null
}

# A first start writes the default settings, here on a desktop without a tray. Then the Snip
# slice, which Linux has none of, becomes one that opens a script, and Quick mode is chosen.
start
check "starts without a tray" seen "ready"
check "and says so" seen "no tray"
python3 "$ci/watcher.py" "$work/late" > "$out/late.log" 2>&1 &
late=$!
check "registers with a tray that comes later" seen "tray registered"
kill "$late"
stop
# Kept as a new install has it: its targets are tried later.
cp "$config" "$out/first.json"
printf '#!/bin/sh\ntouch %s/opened\n' "$work" > "$work/open.sh"
chmod +x "$work/open.sh"
jq --arg target "$work/open.sh" '.pick = "quick" | .sets[0].slots |=
  ((map(.label?) | index("Snip") // length) as $at | .[$at] =
  {id: "snip", label: "Snip", icon: "Scan", body: {action: {kind: "open", target: $target}}})' \
  "$config" > "$config.new" && mv "$config.new" "$config"
check "settings changed" grep -q open.sh "$config"
grep -n '"pick"' "$config"

# A system bus of the run's own, where a stand-in for logind answers.
export DBUS_SYSTEM_BUS_ADDRESS
DBUS_SYSTEM_BUS_ADDRESS=$(dbus-daemon --session --fork --print-address)
python3 "$ci/others.py" login "$work/t/login" > "$out/login.log" 2>&1 &
mkdir -p "$work/t"
python3 "$ci/watcher.py" "$work/tray" > "$out/watcher.log" 2>&1 &
sleep 2
start
check "starts again" seen "ready" 2
check "registers in the tray" seen "tray registered" 2
sleep 3
item=$(cat "$work/tray" 2> /dev/null)
gdbus call --session --dest "$item" --object-path /MenuBar --method com.canonical.dbusmenu.GetLayout 0 "int32 -1" "@as []" > "$out/menu.txt"
cat "$out/menu.txt"
check "the menu lists its entries" grep -q "Open Whirl.*Settings.*Quit" "$out/menu.txt"

echo "== opens at the pointer, Escape closes"
xdotool mousemove 400 300
hold
check "opens at the pointer" seen "shown pointer=400,300 x=140 y=40 size=520"
check "draws" seen "painted session=1"
sleep 0.5
shot open
xdotool key Escape
check "Escape closes" seen "close reason=esc"
letgo
sleep 1

echo "== inside the screen at its corner, and by the tray menu"
gdbus call --session --dest "$item" --object-path /MenuBar --method com.canonical.dbusmenu.Event 1 clicked "<0>" 0 > /dev/null
check "opens from the tray" seen "painted session=2"
xdotool key Escape
check "Escape closes it" seen "close reason=esc" 2
xdotool mousemove 1275 795
hold
check "stays on the screen" seen "x=760 y=280 size=520"
xdotool key Escape
letgo
sleep 1

echo "== Quick mode: letting go runs the slice under the pointer"
xdotool mousemove 400 300
hold
check "opens again" seen "painted session=4"
sleep 0.5
read -r x y <<< "$(where Snip)"
xdotool mousemove $((x - 3)) "$y" mousemove "$x" "$y"
sleep 0.5
shot quick
letgo
check "a slice runs on release" seen "run kind=open"
sleep 2
check "it opened the script" test -f "$work/opened"

echo "== with Caps Lock and Num Lock"
xdotool key Caps_Lock key Num_Lock
tap
check "opens with the locks on" seen "painted session=5"
xdotool key Escape Caps_Lock key Num_Lock
sleep 1

echo "== one running copy"
timeout 10 "$bin/whirl"
check "a second start leaves" test $? -eq 0
check "and says so" seen "already running"
check "and the running copy is asked for its settings" seen "settings asked"
check "which opens them" seen "settings open ms="
sleep 1
xdotool key Escape
check "and Escape closes them" seen "settings closed"
sleep 1

echo "== a file dropped on a slice converts"
drop=$work/drop
mkdir -p "$drop"
printf 'name,count\none,1\ntwo,2\n' > "$drop/table.csv"
python3 "$ci/source.py" "$drop/table.csv" > "$out/source.log" 2>&1 &
source_pid=$!
says() { grep -qF -- "$1" "$out/source.log"; }
# Moves the pointer by $1, $2 and a pixel more on every other turn, until the source says $3.
until_says() {
  for i in $(seq 60); do
    move $(($1 + i % 2)) "$2"
    sleep 0.25
    says "$3" && return 0
  done
  return 1
}
# Its window is there and it is reading once it feels the pointer.
check "the source is there" until_says 120 150 "pointer over"
xdotool mousedown 1
for _ in $(seq 60); do
  says "pressed" && break
  sleep 0.25
done
check "the drag begins" until_says 134 165 "drag began"
for x in 130 140 200 300 450 600; do
  xdotool mousemove "$x" 350
  sleep 0.2
done
hold
check "opens during a drag" seen "open mode=drag"
sleep 0.5
if grep -qF "drag enter files=1" "$log"; then echo "NOTE taken with the pointer at rest"; else echo "NOTE not taken with the pointer at rest"; fi
xdotool mousemove 605 355 mousemove 610 350 mousemove 600 350
check "takes the file" seen "drag enter files=1"
check "offers formats" seen "menu pages="
sleep 1
onto JSON || onto "" || check "the wheel shows where to drop" false
sleep 0.5
shot drop
letgo
sleep 0.3
xdotool mouseup 1
check "gets the drop" seen "drag drop files=1"
check "converts" seen "convert done converted=1 failed=0"
sleep 1
shot converted
ls -l "$drop"
check "wrote a file beside it" bash -c "[ \$(ls '$drop' | wc -l) -ge 2 ]"
kill "$source_pid" 2> /dev/null
xdotool key Escape
sleep 6

cat "$out/source.log"

echo "== without a compositor"
kill "$compositor"
sleep 2
xdotool mousemove 640 400
before=$(count "painted session=")
hold
check "opens without a compositor" seen "painted session=" $((before + 1))
sleep 1
shot opaque
xdotool key Escape
letgo

echo "== idle"
sleep 5
awk '/^VmRSS/ {printf "idle rss MB=%.1f\n", $2/1024}' "/proc/$pid/status"
awk '/^Private_(Clean|Dirty)/ {kb += $2} END {printf "idle private MB=%.1f\n", kb/1024}' "/proc/$pid/smaps_rollup"
grep -F -e 'painted session=' -e 'warmed ms=' "$log"
check "still running" kill -0 "$pid"
. "$ci/x11-actions.sh"
gdbus call --session --dest "$item" --object-path /MenuBar --method com.canonical.dbusmenu.Event 5 clicked "<0>" 0 > /dev/null
check "Quit ends it" seen "quit"
stop

# The program in a folder whose name a shell or a careless reader would take apart.
echo "== start at sign-in"
# No %: GLib looks for the program before it undoes %%, so it finds none. The unit test has it.
odd="$work/an \"odd\" \$place;"
mkdir -p "$odd"
cp "$bin/whirl" "$odd/whirl"
entry=$XDG_CONFIG_HOME/autostart/whirl.desktop
WHIRL_E2E_AUTOSTART=on "$odd/whirl" --settings &
pid=$!
check "is turned on" seen "autostart=true"
grep -F "settings apps=" "$log"
stop
cat "$entry"
before=$(count "x11: ready")
gio launch "$entry" > "$out/autostart.log" 2>&1 &
check "the desktop's own reader starts it from the file" seen "x11: ready" $((before + 1))
pkill -f 'place;/whirl$'
sleep 1
before=$(count "autostart=false")
WHIRL_E2E_AUTOSTART=off "$bin/whirl" --settings &
pid=$!
check "is turned off" seen "autostart=false" $((before + 1))
check "and its file is gone" test ! -e "$entry"
stop

cp "$log" "$out/whirl.log"
cp "$config" "$out/config.json"
echo "::group::log"
cat "$log"
echo "::endgroup::"
exit $failed
