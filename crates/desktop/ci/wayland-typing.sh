# Sourced by the Wayland drives after wayland-files.sh: text into the program in front, and the
# selected text. `$typing` is `portal` or `keyboard`: how the desktop types.

echo "== typing into the program in front"
# What passes between the field and the compositor is kept, for a failing run.
WAYLAND_DEBUG=1 GDK_BACKEND=wayland python3 "$ci/target.py" typed "$work/typed" > "$out/typed.log" 2>&1 &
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
  echo "move 500 400" >&9
  opened=$(count "painted session=")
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

echo "== a text of two lines is pasted, and Enter is never pressed"
sleep 1
jq '(.sets[0].slots[] | select(.label? == "Type")) |= (.body.action.text = "one\ntwo")' \
  "$config" > "$config.new" && mv "$config.new" "$config"
sleep 3
timeout 10 wl-copy kept-before
echo "move 500 400" >&9
sleep 0.3
opened=$(count "painted session=")
"$bin/whirl" --open
check "opens for two lines" seen "painted session=" $((opened + 1))
sleep 0.7
onto Type
sleep 0.5
"$bin/whirl" --release
sleep 4
two_lines() { [[ $(cat "$work/typed.text") == *$'one\ntwo'* ]]; }
check "both lines arrive" two_lines
if ! two_lines; then
  echo "the field holds: $(od -An -c "$work/typed.text")"
  grep -E 'data_device|data_offer|wl_keyboard.*\.(enter|leave|keymap|modifiers|key)\(' "$out/typed.log" | tail -60
fi
check "by Ctrl+V" grep -qx 'ctrl+v' "$work/typed.keys"
no_enter() { ! grep -qE '(return|enter|linefeed)$' "$work/typed.keys"; }
check "and no Enter" no_enter
# GNOME keeps the pasted text: its clipboard cannot be read this way.
if [ "${XDG_CURRENT_DESKTOP:-}" != GNOME ]; then
  clipboard_back() { [ "$(timeout 5 wl-paste -n)" = kept-before ]; }
  check "the clipboard is put back" clipboard_back
fi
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
  check "lists the window behind" seen "One@"
  onto One
  sleep 0.5
  "$bin/whirl" --release
  sleep 2
  check "switches to it" bash -c 'swaymsg -t get_tree | jq -e ".. | select(.focused? == true and .app_id? == \"one\")" > /dev/null'
  kill "$one" "$two" 2> /dev/null
  sleep 1
fi
