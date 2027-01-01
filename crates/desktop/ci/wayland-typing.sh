# Sourced by the Wayland drives after wayland-files.sh: text into the program in front, and the
# selected text. `$typing` is `portal` where the desktop can type, else `copy`.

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
  check "copies it instead" test "$(timeout 5 wl-paste --no-newline)" = 'hé ✓'
  check "and says so" seen "paste it by hand"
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
