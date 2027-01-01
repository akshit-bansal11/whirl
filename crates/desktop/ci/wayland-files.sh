# Sourced by the Wayland drives: files from a drag and from the clipboard to the converter. It
# needs `seen`, `check`, `count`, `where`, `onto`, `$bin`, `$ci`, `$work`, `$out` and `$top`
# of the drive, and an input program on descriptor 9 that takes `move X Y`, `down` and `up`.

# Hovers the JSON ring of a converter wheel and picks the formatted one.
convert_pick() {
  local before=$1
  sleep 1
  check "the formats arrive" seen "JSON@"
  onto JSON
  sleep 2
  onto Formatted
  sleep 0.7
  echo down >&9
  sleep 0.1
  echo up >&9
  check "converts it" seen "convert done converted=1 failed=0" $((before + 1))
  sleep 7
}

echo "== files dragged onto the wheel"
mkdir -p "$work/drop" "$work/clip"
printf 'name,count\none,1\n' > "$work/drop/table.csv"
cp "$work/drop/table.csv" "$work/clip/table.csv"
GDK_BACKEND=wayland python3 "$ci/source.py" "$work/drop/table.csv" > "$out/source.log" 2>&1 &
source_pid=$!
sleep 4
done_before=$(count "convert done converted=1 failed=0")
echo "move 180 180" >&9
sleep 0.5
echo "move 200 200" >&9
sleep 0.5
echo down >&9
for step in 210 225 240 260 280 300; do
  sleep 0.2
  echo "move $step $step" >&9
done
sleep 0.5
check "the drag begins" grep -q "drag began" "$out/source.log"
opened=$(count "painted session=")
"$bin/whirl" --open
check "opens during the drag" seen "painted session=" $((opened + 1))
sleep 1
if [ "$(count "drag enter files=1")" -gt 0 ]; then echo "NOTE taken with the pointer at rest"; else echo "NOTE not taken with the pointer at rest"; fi
for step in 304 300 304 300; do
  sleep 0.3
  echo "move $step $step" >&9
done
check "takes the file" seen "drag enter files=1"
sleep 1
read -r x y <<< "$(where JSON)"
echo "move $((${x:-300} - 3)) $((${y:-200} + ${top:-0}))" >&9
sleep 0.3
echo "move ${x:-300} $((${y:-200} + ${top:-0}))" >&9
sleep 0.5
echo up >&9
check "gets the drop" seen "drag drop files=1"
"$bin/whirl" --release
move_away() { echo "move 20 700" >&9; sleep 0.3; }
move_away
convert_pick "$done_before"
check "a file beside the dragged one" test -f "$work/drop/table.json"
kill "$source_pid" 2> /dev/null

echo "== files copied in a file manager"
printf 'file://%s\r\n' "$work/clip/table.csv" | timeout 10 wl-copy --type text/uri-list
done_before=$(count "convert done converted=1 failed=0")
opened=$(count "painted session=")
echo "move 500 400" >&9
sleep 0.3
"$bin/whirl" --open
check "opens" seen "painted session=" $((opened + 1))
sleep 0.7
onto Clip
sleep 0.5
"$bin/whirl" --release
convert_pick "$done_before"
check "a file beside the copied one" test -f "$work/clip/table.json"
