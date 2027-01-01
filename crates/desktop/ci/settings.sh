# The settings window, driven by the keys and the mouse, and read as a screen reader reads it.
# Part of drive.sh, which has the helpers and the app.

cmd=1048576
pristine_target='{"kind":"open","target":"https://example.com"}'
ax() { "$poke" ax "$pid" "$@"; }
click() { # <start of a name> [role]
  local x='' y=''
  read -r x y <<<"$(ax at "$@")"
  if [ -z "$x" ]; then echo "no element: $*"; failed=1; return 1; fi
  "$poke" "move:$x:$y" "down:$x:$y" "up:$x:$y" sleep:600
}
there() { ax at "$@" >/dev/null; }
opened() { have 'settings window opened'; }
closed() { have 'settings window closed'; }
# A second start asks the running copy, which is how `--settings` reaches it too.
show() {
  local n
  n=$(opened)
  "$app/Contents/MacOS/whirl" --settings
  more 'settings window opened' "$n"
  sleep 1
}
shut() {
  local n
  n=$(closed)
  "$poke" tap:13:$cmd sleep:300
  more 'settings window closed' "$n"
}
memory() { # <when>: prints both figures, leaves them in rss and print
  rss=$(ps -o rss= -p "$pid" | awk '{printf "%d", $1/1024}')
  print=$(footprint -p "$pid" 2>/dev/null | grep -oE 'Footprint: [0-9.]+ [KMG]B' | head -1)
  echo "memory $1: rss=${rss}MB $print"
}
# A first start, straight into the window.
start_settings() {
  local n
  kill_app
  n=$(opened)
  open -n "$app" --args --settings "$@"
  more 'settings window opened' "$n"
  sleep 3
  pid=$(pgrep -f 'Whirl.app/Contents/MacOS/whirl' | head -1)
}
named() { # <page>: a picture, the tree, and whether every control has a name
  shot "settings-$mode-$1"
  ax dump >"$out/ax-$mode-$1.txt"
  check "$mode $1: every control has a role and a name" ax unnamed
}

echo "== settings: every page, light and dark"
use "$pristine_target"
for mode in light dark; do
  if [ "$mode" = dark ]; then
    start_settings --e2e-dark
  else
    start_settings
  fi
  check "$mode: --settings opens the window" there General
  named wheels
  click 'Wheel: ' && named wheel-name
  click '+ New wheel' && named new-wheel
  click General && named general
  "$poke" move:700:400 scroll:-60
  named general-look
  click Converter && sleep 2 && named converter
  click Add-ons && sleep 1 && named addons
  check "$mode: the licence is on the page" grep -q BSD-3 "$out/ax-$mode-addons.txt"
  check "$mode: Command+W closes" shut
done

# Nothing here is a video site: the one real download is a model and its engine, from GitHub. A
# bundle made elsewhere is left as it is signed.
if [ -z "${APP:-}" ]; then
  echo "== settings: add-ons, progress, cancel, download and remove"
  record="$HOME/Library/Application Support/Whirl/addons/upscale-fast.addon.json"
  conv=$app/Contents/MacOS/whirl-convert
  figures() { ax dump | grep -qE 'of [0-9.]+ MB'; }
  use "$pristine_target"
  start_settings
  click Add-ons
  # In the converter's place, one that says how far it is and never ends.
  mv "$conv" "$work/whirl-convert.real"
  printf '#!/bin/sh\nread -r _\necho %s\nexec sleep 60\n' \
    "'{\"event\":\"progress\",\"done\":5000000,\"total\":10000000}'" >"$conv"
  chmod +x "$conv"
  click 'Download Fast'
  sleep 2
  check "shows how far it is" figures
  shot settings-addons-progress
  click 'Cancel Fast'
  sleep 2
  check "Cancel ends it" there 'Download Fast'
  check "and no figures stay" bash -c "! '$poke' ax $pid dump | grep -qE 'of [0-9.]+ MB'"
  check "and nothing is installed" test ! -e "$record"
  mv -f "$work/whirl-convert.real" "$conv"
  click 'Download Fast'
  for _ in $(seq 120); do
    [ -e "$record" ] && break
    sleep 1
  done
  sleep 3
  check "downloads for real" test -e "$record"
  check "and offers to remove it" there 'Remove Fast'
  shot settings-addons-installed
  click 'Remove Fast'
  sleep 2
  check "Remove takes it away" test ! -e "$record"
  shut
fi

echo "== settings: opens from the menu bar"
start_settings
shut
n=$(opened)
ax menu
check "the menu bar's Settings opens it" more 'settings window opened' "$n"
sleep 1
n=$(closed)
"$poke" tap:53:0 sleep:500
check "Escape closes it" more 'settings window closed' "$n"

echo "== settings: a change is saved, and Command+Z outside a field takes it back"
use "$pristine_target"
start_settings
before=$(jq -r '.sets[0].name' "$config")
click 'Wheel: '
click 'Wheel name' AXTextField
"$poke" tap:0:$cmd type:Renamed sleep:1500
check "the new name is in config.json" jq -e '.sets[0].name == "Renamed"' "$config"
check "and says Saved" there Saved
shot settings-saved
click 'Wheel: Renamed'
"$poke" tap:6:$cmd sleep:1500
check "Command+Z restores the name" test "$(jq -r '.sets[0].name' "$config")" = "$before"

echo "== settings: a wrong value is refused, and closing asks"
slot=$(ax dump | grep -m1 -oE 'name="Item [0-9]+ of [0-9]+, Snip[^"]*"' | sed 's/name="//; s/"$//')
click "$slot"
click Address AXTextField
cp "$config" "$work/kept.json"
"$poke" tap:0:$cmd type:abc sleep:1500
check "says Not saved" there 'Not saved'
check "the old file is kept" cmp "$config" "$work/kept.json"
shot settings-refused
"$poke" tap:13:$cmd sleep:800
check "closing asks" there 'Close without saving?'
shot settings-asks
click 'Keep editing'
check "Keep editing stays" there General
"$poke" tap:13:$cmd sleep:800
n=$(closed)
click 'Close without saving'
check "Close without saving closes" more 'settings window closed' "$n"
check "and the file is still the old one" cmp "$config" "$work/kept.json"

echo "== settings: three levels, add, move, delete, into a submenu and back"
# The names of the first item of the wheel and of all that is in it, in order.
first_item() { jq -r '[.sets[0].slots[0] | .. | objects | .label? // empty] | join(",")' "$config"; }
use "$pristine_target"
start_settings
click 'Item 1 of'
click 'Submenu item 1 of'
click 'Make it a submenu'
"$poke" sleep:1500
check "a second-level item becomes a submenu" test "$(first_item)" = Apps,TextEdit,TextEdit,Calc,Terminal,Tasks,Finder
click 'Third level item 1 of'
click Website AXButton
"$poke" sleep:1500
check "the row below adds on the third level" test "$(first_item)" = Apps,TextEdit,TextEdit,Website,Calc,Terminal,Tasks,Finder
shot settings-levels
named levels
click 'Third level item 2 of'
"$poke" tap:126:$opt sleep:1500
check "Option+Up moves it" test "$(first_item)" = Apps,TextEdit,Website,TextEdit,Calc,Terminal,Tasks,Finder
"$poke" tap:51:0 sleep:1500
check "Backspace deletes it" test "$(first_item)" = Apps,TextEdit,TextEdit,Calc,Terminal,Tasks,Finder
# Down goes out to the item of the second level, which can be a single item again.
"$poke" tap:125:0 sleep:800
click 'Make it a single item'
"$poke" sleep:1500
check "and a single item again" test "$(first_item)" = Apps,TextEdit,Calc,Terminal,Tasks,Finder
click 'Item 1 of'
click 'Make it a single item' || true
check "a full submenu is asked about first" there 'Remove the rest'
shot settings-flatten
click 'Keep the submenu'
click 'Add item'
"$poke" sleep:1500
check "Add item adds to the level that is chosen" test "$(jq '.sets[0].slots | length' "$config")" = 9
shut

echo "== settings: the wheel editor, driven by the mouse"
jq '.sets[0].slots = (["A", "B", "C"] | map({id: ("drive-" + ascii_downcase), label: ., icon: "lib:folder",
  body: {action: {kind: "open", target: "https://example.com"}}}))' "$config" >"$work/three.json" &&
  cp "$work/three.json" "$config"
start_settings
# The middle of the first element whose whole name matches.
pos() {
  ax dump | grep -m1 -E "name=\"$1\"" |
    sed -E 's/.* at=(-?[0-9.]+),(-?[0-9.]+) ([0-9.]+)x([0-9.]+).*/\1 \2 \3 \4/' |
    awk '{printf "%d %d", $1 + $3 / 2, $2 + $4 / 2}'
}
item() { pos "Item [0-9]+ of [0-9]+, $1[^\"]*"; }
sub() { pos "Submenu item [0-9]+ of [0-9]+, $1[^\"]*"; }
between() { awk -v a="$1" -v b="$2" 'BEGIN {split(a, p); split(b, q); printf "%d %d", (p[1] + q[1]) / 2, (p[2] + q[2]) / 2}'; }
drag() { # <"x y"> <"x y"> [picture]
  local x y u v
  read -r x y <<<"$1"
  read -r u v <<<"$2"
  if [ -z "${x:-}" ] || [ -z "${u:-}" ]; then
    echo "nothing to drag: '$1' to '$2'"
    failed=1
    return 1
  fi
  "$poke" "move:$x:$y" "down:$x:$y" sleep:200 "drag:$((u + 1)):$v" "drag:$u:$v" sleep:100
  [ -z "${3:-}" ] || shot "$3"
  "$poke" "up:$u:$v" sleep:900
}
names() { jq -r '[.sets[0].slots[].label] | join(",")' "$config"; }
deep() { jq -e "$1" "$config" >/dev/null; }
click Command AXButton
"$poke" sleep:1500
check "an item is added" test "$(names)" = A,B,C,Command
drag "$(item Command)" "$(between "$(item A)" "$(item B)")" settings-editor-mark
check "and dragged between two others" test "$(names)" = A,Command,B,C
drag "$(pos Submenu)" "$(between "$(item A)" "$(item C)")"
check "a submenu from the row of new items" deep '.sets[0].slots | length == 5'
drag "$(item Command)" "$(item Submenu)"
check "an item is dragged into the submenu" deep '[.sets[0].slots[].body.ring // empty | .[].label] | index("Command") != null'
shot settings-editor-submenu
# B and C are neighbours here; A and B are not once the submenu sits between them.
drag "$(sub Command)" "$(between "$(item B)" "$(item C)")"
check "and out of it again" deep '[.sets[0].slots[].label] | index("Command") != null'
"$poke" tap:6:$cmd sleep:1500
check "undo puts it back" deep '[.sets[0].slots[].label] | index("Command") == null'
drag "$(pos Submenu)" "$(item Submenu)"
check "a submenu inside the submenu" deep '[.sets[0].slots[].body.ring // empty | .[] | has("items")] | any'
# The new submenu shows its own level: closed, so that its neighbours are on the ring again.
click 'Submenu item 3 of'
drag "$(sub Command)" "$(sub Submenu)"
check "a third level is made" deep '[.sets[0].slots[].body.ring // empty | .[].items // empty | .[].label] | index("Command") != null'
shot settings-editor-third
drag "$(item B)" "$(pos Bin)"
check "the bin takes an item" deep '.sets[0].slots | length == 3'
"$poke" tap:6:$cmd sleep:1500
check "undo brings it back" deep '.sets[0].slots | length == 4'
click 'Change icon'
check "the icon box opens the library" there 'Search icons'
shot settings-editor-icons
click 'Change icon'
named editor
cp "$config" "$out/settings-editor.json"
shut

echo "== settings: the steps of an item are reordered by the keys"
use "$pristine_target"
jq '.sets[0].slots = [{id: "drive-steps", label: "Steps", icon: "lib:folder", body: {action: {kind: "combo", steps: [
  {kind: "open", target: "https://example.com"}, {kind: "keys", keys: "Win+A"}, {kind: "paste", text: "two"}]}}},
  .sets[0].slots[1], .sets[0].slots[2]]' "$config" >"$work/combo.json" && cp "$work/combo.json" "$config"
kinds() { jq -r '[.sets[0].slots[0].body.action.steps[].kind] | join(",")' "$config"; }
start_settings
click 'Item 1 of'
click Address AXTextField
# Back from the first step's address: its kind, Remove, Add, the list of steps.
for _ in 1 2 3 4; do "$poke" tap:48:131072 sleep:200; done
"$poke" tap:125:$opt sleep:1500
check "Option+Down moves the first step down" test "$(kinds)" = keys,open,paste
"$poke" tap:125:$opt sleep:1500
check "and again, the list keeping the keyboard" test "$(kinds)" = keys,paste,open
"$poke" tap:126:$opt sleep:1500
check "Option+Up moves it back up" test "$(kinds)" = keys,open,paste
check "the list says how" there 'Steps, Option+Up or Down moves'
shot settings-steps
shut
start_settings
check "the order is read back from the file" there 'Steps, Option+Up or Down moves'
check "and is still in it" test "$(kinds)" = keys,open,paste
shut

echo "== settings: own icons, set and removed by right click, Control-click and Delete"
use "$pristine_target"
icons="$(dirname "$config")/icons"
own() { find "$icons" -name '*.json' 2>/dev/null | wc -l | tr -d ' '; }
icon() { jq -r '.sets[0].slots[0].icon' "$config"; }
had=$(own)
before=$(icon)
start_settings
click 'Item 1 of'
for r in 3 6 9; do
  click 'Change icon'
  printf '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="%s"/></svg>' "$r" | pbcopy
  click 'Paste SVG'
  "$poke" sleep:3000
done
check "three own icons are made" test "$(own)" = $((had + 3))
check "and the item has one" bash -c "jq -e '.sets[0].slots[0].icon | startswith(\"own:\")' '$config'"
rclick() { # <button: r or c> <start of a name>
  local x='' y=''
  read -r x y <<<"$(ax at "$2")"
  if [ -z "$x" ]; then echo "no element: $2"; failed=1; return 1; fi
  "$poke" "move:$x:$y" "$1down:$x:$y" "$1up:$x:$y" sleep:1500
}
click 'Change icon'
for _ in 1 2 3; do "$poke" tap:6:$cmd sleep:800; done
check "undo takes the icon back" test "$(icon)" = "$before"
# Undo could still bring them back until the window is closed.
shut
start_settings
click 'Item 1 of'
click 'Change icon'
rclick r 'Own icon'
check "a right click removes one" test "$(own)" = $((had + 2))
rclick c 'Own icon'
check "a Control-click removes one" test "$(own)" = $((had + 1))
click 'Search icons' AXTextField
# Back from the search box: Paste SVG, Choose file, the own icon.
for _ in 1 2 3; do "$poke" tap:48:131072 sleep:200; done
"$poke" tap:51:0 sleep:1500
check "Delete removes the focused one" test "$(own)" = "$had"
shot settings-own-removed
shut

echo "== settings: the look"
use "$pristine_target"
start_settings
click General
"$poke" move:700:400 scroll:-60
for name in Font 'Font size' 'Wheel size' 'Icon size' 'Icon weight'; do
  check "the look has $name" there "$name" AXPopUpButton
done
shot settings-look
click 'Icon weight' AXPopUpButton
# One down from "Normal" is "Bold".
"$poke" tap:125:0 sleep:300 tap:36:0 sleep:1500
check "the icon weight is saved" jq -e '.. | strings | select(ascii_downcase == "bold")' "$config"
click 'Reset look'
"$poke" sleep:1500
check "Reset look takes it back" bash -c "! jq -e '.. | strings | select(ascii_downcase == \"bold\")' '$config'"
shut

echo "== settings: the shortcut is recorded"
show
click General
click 'Open Whirl with' AXTextField
"$poke" tap:13:$opt sleep:1500
check "Option+W is the shortcut" jq -e '.hotkey == "Alt+KeyW"' "$config"
"$poke" tap:12:$opt sleep:1500
check "and Option+Q again" jq -e '.hotkey == "Alt+KeyQ"' "$config"

echo "== settings: start at login, on and off, read back from the system"
click 'Start at login' AXCheckBox
check "is turned on" seen "autostart asked=true now=true"
shot settings-login
click 'Start at login' AXCheckBox
check "is turned off" seen "autostart asked=false now=false"
grep -F 'autostart asked' "$log"

echo "== settings: Command+Q quits"
"$poke" tap:12:$cmd sleep:2000
check "has quit" bash -c "! kill -0 $pid 2>/dev/null"

echo "== settings: memory goes back"
ready=$(have ready)
open -n "$app"
more ready "$ready"
sleep 5
pid=$(pgrep -f 'Whirl.app/Contents/MacOS/whirl' | head -1)
memory "before the window"
show
memory "window open"
shut
sleep 5
memory "after one close"
first=$rss
for _ in $(seq 9); do
  show
  shut
done
sleep 5
memory "after ten"
check "ten opens and closes do not grow memory" test $((rss - first)) -le 15
check "still running" kill -0 "$pid"
kill_app
