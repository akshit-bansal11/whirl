#!/usr/bin/env bash
# Drives the settings window on an X screen of its own, large enough for twice the size. Run it
# under `dbus-run-session`:
#   crates/desktop/ci/settings-linux.sh <dir with the built programs> <dir for the log and screenshots>
set -uo pipefail
bin=$(cd "$1" && pwd)
ci=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)
work=$(mktemp -d)
export HOME=$work/home XDG_CONFIG_HOME=$work/home/config XDG_DATA_HOME=$work/home/data
mkdir -p "$HOME"
log=$XDG_DATA_HOME/whirl/logs/whirl.log
config=$XDG_CONFIG_HOME/whirl/config.json
entry=$XDG_CONFIG_HOME/autostart/whirl.desktop
failed=0
export DISPLAY=:98 NO_AT_BRIDGE=1

Xvfb :98 -noreset -screen 0 1920x1400x24 +extension RANDR > "$out/settings-xvfb.log" 2>&1 &
xvfb=$!
sleep 2
openbox > /dev/null 2>&1 &
wm=$!
sleep 1

seen() { # <fixed text> [times]
  for _ in $(seq 60); do
    [ "$(grep -cF -- "$1" "$log" 2> /dev/null)" -ge "${2:-1}" ] 2> /dev/null && return 0
    sleep 0.25
  done
  return 1
}
count() { grep -cF -- "$1" "$log" 2> /dev/null || true; }
check() { # <name> <command...>
  local name=$1
  shift
  if "$@"; then echo "PASS $name"; else
    echo "FAIL $name"
    failed=1
  fi
}
# Where the control named $1 is, from the last line that says.
at() {
  grep -F 'settings ui ' "$log" | tail -1 | sed 's/.*at=\[//; s/\]$//' | tr ';' '\n' |
    awk -F@ -v name="$1" '$1 == name { print $2; exit }' | tr , ' '
}
has() { [ -n "$(at "$1")" ]; }
click() {
  local x y
  sleep 0.4
  read -r x y <<< "$(at "$1")"
  if [ -z "${x:-}" ]; then
    echo "no control $1"
    failed=1
    return 1
  fi
  xdotool mousemove --window "$wid" "$x" "$y" click 1
  sleep 0.4
}
# The value of the settings file that jq's $1 names becomes $2.
saved() {
  for _ in $(seq 40); do
    [ "$(jq -r "$1" "$config")" = "$2" ] && return 0
    sleep 0.25
  done
  echo "config holds: $(jq -c "$1" "$config")"
  return 1
}
opened() {
  wid=$(timeout 15 xdotool search --sync --onlyvisible --name '^Whirl settings$' | head -1)
  xdotool windowactivate --sync "$wid"
  sleep 0.8
}
open() {
  local before
  before=$(count "settings open ms=")
  timeout 10 "$bin/whirl"
  seen "settings open ms=" $((before + 1)) || return 1
  opened
}
close() {
  local before
  before=$(count "settings closed")
  xdotool key alt+F4
  seen "settings closed" $((before + 1))
}
shot() { sleep 0.5 && import -window "$wid" "$out/settings-$1.png" || echo "no screenshot $1"; }
memory() { awk '/^VmRSS/ { print $2 }' "/proc/$pid/status"; }
handles() { find "/proc/$pid/fd" -mindepth 1 | wc -l; }
stop() {
  kill "$pid" 2> /dev/null
  wait "$pid" 2> /dev/null
}

echo "== without a file chooser there is nothing to press for one"
"$bin/whirl" &
pid=$!
check "starts" seen "ready"
stop
printf 'x\n' > "$work/picked.txt"
jq '.sets[0].slots[0] = {id: "folder", label: "Folder", icon: "lib:folder",
  body: {action: {kind: "open", target: "/tmp"}}}' "$config" > "$config.new" && mv "$config.new" "$config"
"$bin/whirl" --settings &
pid=$!
check "opens by --settings" seen "settings open ms="
opened
click row1
check "the path field stays" has "Which file or folder?"
check "no Browse button" test -z "$(at 'Browse file...')"
stop

echo "== memory, and ten opens"
printf '1' > "$work/picked.txt.scheme"
python3 "$ci/others.py" portal "$out/settings-portal.log" "$work/picked.txt" > "$out/settings-portal.out" 2>&1 &
portal=$!
sleep 2
before=$(count "ready")
"$bin/whirl" &
pid=$!
check "starts again" seen "ready" $((before + 1))
sleep 3
echo "MEMORY idle, never opened: $(memory) kB, $(handles) handles"
check "a second start opens" open
echo "MEMORY open: $(memory) kB, $(handles) handles"
check "Alt+F4 closes" close
sleep 2
first_memory=$(memory) first_handles=$(handles)
echo "MEMORY closed once: $first_memory kB, $first_handles handles"
all=true
for _ in $(seq 9); do
  { open && close; } || all=false
done
check "nine more times" $all
sleep 3
echo "MEMORY closed ten times: $(memory) kB, $(handles) handles"
check "memory does not grow" test "$(memory)" -lt $((first_memory + 8192))
check "handles do not grow" test "$(handles)" -le "$first_handles"

echo "== every page, dark and light"
for scheme in 1 2; do
  name=dark
  [ $scheme = 2 ] && name=light
  printf '%s' $scheme > "$work/picked.txt.scheme"
  check "opens $name" open
  click row1
  shot "wheel-$name"
  click row0
  shot "hub-$name"
  click "+ New wheel"
  shot "new-wheel-$name"
  click General
  shot "general-$name"
  click Converter
  sleep 2
  shot "converter-$name"
  click Add-ons
  sleep 1
  shot "addons-$name"
  close || failed=1
done
printf '1' > "$work/picked.txt.scheme"

echo "== rename a wheel, in several layouts"
check "opens" open
click row0
click "Wheel name"
xdotool key ctrl+a
xdotool type --delay 80 "Renamed"
check "the new name is saved" saved '.sets[0].name' Renamed
# Keys by their place: what they type is the layout's.
xdotool key ctrl+a
setxkbmap ru && sleep 0.5 && xdotool key 24 25
setxkbmap gr && sleep 0.5 && xdotool key 38
setxkbmap de && sleep 0.5 && xdotool key ISO_Level3_Shift+24 && xdotool key 21 26
setxkbmap us && sleep 0.5
check "Cyrillic, Greek, AltGr and a dead key type" saved '.sets[0].name' 'йцα@é'

echo "== copy and paste"
xdotool key ctrl+a ctrl+c
sleep 0.5
check "copy puts it on the clipboard" test "$(timeout 3 xclip -o -selection clipboard)" = 'йцα@é'
check "what is marked is the primary selection" test "$(timeout 3 xclip -o -selection primary)" = 'йцα@é'
printf 'Pasted' | xclip -i -selection clipboard > /dev/null 2>&1
xdotool key ctrl+a ctrl+v
check "paste is saved" saved '.sets[0].name' Pasted

echo "== a value that is refused"
xdotool key ctrl+a
xdotool type --delay 30 "a name that is far too long to be a wheel name"
sleep 1.5
check "the old file is kept" test "$(jq -r '.sets[0].name' "$config")" = Pasted
kept=$(jq -r '.sets[0].name' "$config")
shot refused
xdotool key alt+F4
sleep 1
check "closing asks" has "Keep editing"
shot asks
click "Keep editing"
check "and keeping goes on" has "Wheel name"
xdotool key alt+F4
sleep 1
closed=$(count "settings closed")
click "Close without saving"
check "closing without saving closes" seen "settings closed" $((closed + 1))
check "and writes nothing" test "$(jq -r '.sets[0].name' "$config")" = "$kept"

echo "== Tab through a page and back"
check "opens" open
click General
focus() { grep -F 'settings focus ' "$log" | tail -1 | sed 's/.*settings focus //'; }
xdotool key Tab
sleep 0.3
start=$(focus)
steps=0
for i in $(seq 60); do
  xdotool key Tab
  sleep 0.15
  [ "$(focus)" = "$start" ] && steps=$i && break
done
echo "a round of the General page is $steps steps"
check "Tab comes round" test "$steps" -gt 5
for _ in $(seq "$steps"); do
  xdotool key shift+Tab
  sleep 0.15
done
check "and Shift+Tab goes back round" test "$(focus)" = "$start"
shot focus

echo "== start at login"
click "Start at login"
sleep 1
check "the box writes the autostart file" test -f "$entry"
click "Start at login"
sleep 1
check "and removes it" test ! -e "$entry"

echo "== the portal's file chooser"
click "$(jq -r '.sets[0].name' "$config")"
click "row1"
check "Browse is there with a chooser" has "Browse file..."
click "Browse file..."
check "what is chosen is saved" saved '.sets[0].slots[0].body.action.target' "$work/picked.txt"
grep OpenFile "$out/settings-portal.log"
close || failed=1
stop

echo "== the wheel editor, driven"
jq '.sets[0].slots = (["A", "B", "C"] | map({id: ("drive-" + ascii_downcase), label: ., icon: "lib:folder",
  body: {action: {kind: "open", target: "/tmp"}}}))' "$config" > "$config.new" && mv "$config.new" "$config"
drag() { # <from> <to>
  local x y u v
  sleep 0.6
  read -r x y <<< "$(at "$1")"
  read -r u v <<< "$(at "$2")"
  if [ -z "${x:-}" ] || [ -z "${u:-}" ]; then
    echo "no control $1 or $2"
    failed=1
    return 1
  fi
  xdotool mousemove --window "$wid" "$x" "$y" mousedown 1
  sleep 0.2
  xdotool mousemove --window "$wid" $((u + 1)) "$v"
  sleep 0.1
  xdotool mousemove --window "$wid" "$u" "$v"
  sleep 0.1
  [ -z "${3:-}" ] || shot "$3"
  xdotool mouseup 1
  sleep 0.6
}
names='[.sets[0].slots[].label] | join(",")'
inside='[.sets[0].slots[3].body.ring[]?.label] | join(",")'
before=$(count "settings open ms=")
"$bin/whirl" --settings &
pid=$!
check "opens the editor" seen "settings open ms=" $((before + 1))
opened
click Command
check "an item is added" saved "$names" A,B,C,Command
drag row4 gap1 editor-mark
check "and dragged between two others" saved "$names" A,Command,B,C
drag Submenu gap0
check "a submenu from the row of new items" saved '.sets[0].slots | length' 5
# It went before A, which is the end of the ring: it is the last or the first.
sub=$(jq '[.sets[0].slots[].body | has("ring")] | index(true)' "$config")
echo "the submenu is item $sub"
inside="[.sets[0].slots[] | .body.ring // empty | .[].label] | join(\",\")"
command=$(jq '[.sets[0].slots[].label] | index("Command")' "$config")
drag "row$((command + 1))" "row$((sub + 1))"
check "an item is dragged into the submenu" saved "$inside | split(\",\") | index(\"Command\") != null" true
check "and the wheel has one fewer" saved '.sets[0].slots | length' 4
shot editor-submenu
inner=$(jq '[.sets[0].slots[].body.ring // empty | .[].label] | index("Command")' "$config")
drag "kid$inner" gap0
check "and out of it again" saved '[.sets[0].slots[].label] | index("Command") != null' true
xdotool key ctrl+z
check "undo puts it back" saved '.sets[0].slots | length' 4
sub=$(jq '[.sets[0].slots[].body | has("ring")] | index(true)' "$config")
drag Submenu "row$((sub + 1))"
check "a submenu inside the submenu" saved '[.sets[0].slots[].body.ring // empty | .[] | has("items")] | any' true
# The new submenu shows its own level: closed, so that its neighbours are on the ring again.
click kid0
nested=$(jq '[.sets[0].slots[].body.ring // empty | .[] | has("items")] | index(true)' "$config")
inner=$(jq '[.sets[0].slots[].body.ring // empty | .[].label] | index("Command")' "$config")
drag "kid$inner" "kid$nested"
third='[.sets[0].slots[].body.ring // empty | .[].items // empty | .[].label] | index("Command") != null'
check "a third level is made" saved "$third" true
shot editor-third
drag row1 Bin
check "the bin takes an item" saved '.sets[0].slots | length' 3
xdotool key ctrl+z
check "undo brings it back" saved '.sets[0].slots | length' 4
click row1
xdotool keydown Delete
sleep 1.5
xdotool keyup Delete
check "a held Delete takes one item" saved '.sets[0].slots | length' 3
xdotool key ctrl+z
check "and undo brings that back" saved '.sets[0].slots | length' 4
before_keys=$(jq -r "$names" "$config")
click row1
xdotool key ctrl+Down
sleep 1
check "Ctrl+Down moves an item" test "$(jq -r "$names" "$config")" != "$before_keys"
# Another program, beside the settings window, drags a file onto the wheel.
printf 'x\n' > "$work/dropped.txt"
python3 "$ci/source.py" "$work/dropped.txt" small > "$out/settings-source.log" 2>&1 &
source_pid=$!
swid=$(timeout 15 xdotool search --sync --onlyvisible --name '^source$' | head -1)
sleep 1
xdotool mousemove --window "$swid" 60 60 mousedown 1
for i in $(seq 40); do
  xdotool mousemove --window "$swid" $((100 + i % 2 * 20)) 100
  sleep 0.2
  grep -qF "drag began" "$out/settings-source.log" && break
done
read -r u v <<< "$(at gap0)"
xdotool mousemove --window "$wid" $((u + 2)) "$v"
sleep 0.5
xdotool mousemove --window "$wid" "$u" "$v"
sleep 0.5
shot editor-file-drop
xdotool mouseup 1
check "a file from another program lands on the wheel" saved \
  "[.sets[0].slots[].body.action.target // empty] | index(\"$work/dropped.txt\") != null" true
kill "$source_pid" 2> /dev/null
cp "$config" "$out/settings-editor.json"
close || failed=1
stop

echo "== at twice the size"
echo 'Xft.dpi: 192' | xrdb -merge
before=$(count "settings open ms=")
"$bin/whirl" --settings &
pid=$!
check "opens at scale 2" seen "settings open ms=" $((before + 1))
opened
click row1
shot wheel-scale2
click General
shot general-scale2
stop

grep -F "settings open ms=" "$log" | sed 's/.*settings open/open/' | head -3
grep -E "WARN|panic" "$log" | head -20
cp "$log" "$out/settings.log"
cp "$config" "$out/settings-config.json"
kill "$portal" "$wm" "$xvfb" 2> /dev/null
exit $failed
