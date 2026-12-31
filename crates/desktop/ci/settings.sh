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
  open -n "$app" --args --settings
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
    defaults write -g AppleInterfaceStyle Dark
  else
    defaults delete -g AppleInterfaceStyle 2>/dev/null
  fi
  start_settings
  check "$mode: --settings opens the window" there General
  named wheels
  click 'Wheel: ' && named wheel-name
  click '+ New wheel' && named new-wheel
  click General && named general
  click Converter && sleep 2 && named converter
  check "$mode: no Add-ons page" bash -c "! '$poke' ax $pid at Add-ons >/dev/null"
  check "$mode: Command+W closes" shut
done
defaults delete -g AppleInterfaceStyle 2>/dev/null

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
slot=$(ax dump | grep -m1 -oE 'name="Slot [0-9], Snip[^"]*"' | sed 's/name="//; s/"$//')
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

echo "== settings: the shortcut is recorded"
show
click General
click 'Open Whirl with'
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
