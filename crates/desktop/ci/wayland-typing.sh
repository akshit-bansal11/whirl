# Sourced by the Wayland drives after wayland-files.sh: text into the program in front, and the
# selected text. `$typing` is `portal` or `keyboard`: how the desktop types.

echo "== typing into the program in front"
GDK_BACKEND=wayland python3 "$ci/target.py" typed "$work/typed" > "$out/typed.log" 2>&1 &
target_pid=$!
sleep 4
echo "move 500 400" >&9
sleep 0.3
opened=$(count "painted session=")
"$bin/whirl" --open
check "opens" seen "painted session=" $((opened + 1))
sleep 0.7
onto Type
sleep 0.5
"$bin/whirl" --release
if [ "$typing" = portal ]; then
  sleep 4
  ask_typing
  check "types the text" grep -qxF 'hé ✓' "$work/typed.text"
else
  sleep 3
  check "types every character" grep -qxF 'aB äÖü 😀' "$work/typed.text"
  check "and the line break" grep -qx return "$work/typed.keys"
  echo "move 500 400" >&9
  opened=$(count "painted session=")
  "$bin/whirl" --release
  "$bin/whirl" --open
  check "opens again" seen "painted session=" $((opened + 1))
  sleep 0.7
  onto Keys
  sleep 0.5
  "$bin/whirl" --release
  sleep 3
  check "presses the shortcut" grep -qx 'ctrl+shift+t' "$work/typed.keys"
fi
"$bin/whirl" --release
kill "$target_pid" 2> /dev/null
sleep 5

echo "== the selected text"
printf 'https://example.com' | timeout 10 wl-copy --primary
sleep 1
opened=$(count "painted session=")
"$bin/whirl" --open
check "opens" seen "painted session=" $((opened + 1))
sleep 0.7
[ "${XDG_CURRENT_DESKTOP:-}" = GNOME ] || check "the selected text is seen" seen "selected=true"
grep -F 'state session=' "$log" | tail -1
"$bin/whirl" --release
sleep 3

if [ -n "${SWAYSOCK:-}" ]; then
  echo "== the open windows"
  # Marked text would open the wheel for text.
  timeout 10 wl-copy --primary --clear
  foot --app-id=one --title=one sh -c 'sleep 60' > /dev/null 2>&1 &
  one=$!
  sleep 1
  foot --app-id=two --title=two sh -c 'sleep 60' > /dev/null 2>&1 &
  two=$!
  sleep 2
  move_to() { echo "move $1 $2" >&9; sleep 0.3; }
  move_to 500 400
  opened=$(count "painted session=")
  "$bin/whirl" --open
  check "opens" seen "painted session=" $((opened + 1))
  sleep 0.7
  onto Windows
  sleep 2
  check "lists the window behind" seen "one@"
  onto one
  sleep 0.5
  "$bin/whirl" --release
  sleep 2
  check "switches to it" bash -c 'swaymsg -t get_tree | jq -e ".. | select(.focused? == true and .app_id? == \"one\")" > /dev/null'
  kill "$one" "$two" 2> /dev/null
  sleep 1
fi
