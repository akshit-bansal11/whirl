# Sourced by the KDE and GNOME drive: other scales, and on KDE a second screen. The first screen is
# 1280 pixels wide.

echo "== scales"
if [ "$desktop" = kde ]; then
  export QT_QPA_PLATFORM=wayland
  kscreen-doctor -o 2>&1 | head -30
fi
for wanted in 1.25 1.5 2; do
  if [ "$desktop" = kde ]; then
    kscreen-doctor "output.Virtual-0.scale.$wanted" "output.Virtual-1.position.$(awk "BEGIN {print int(1280 / $wanted)}"),0" 2>&1 | head -5
    scale=$wanted
  else
    scale=$(python3 "$ci/scale.py" "$wanted")
    send size $(awk "BEGIN {printf \"%.0f %.0f\", 1280 / $scale, 800 / $scale}")
  fi
  sleep 4
  calm
  # Never more than the screen is high: at scale 2 it is 400 logical pixels.
  side=$(awk "BEGIN {s = 520 * $scale; printf \"%.0f\", (s > 800 ? 800 : s)}")
  move 300 200
  opened=$(count "painted session=")
  "$bin/whirl" --open
  check "opens at scale $scale" seen "painted session=" $((opened + 1))
  sleep 1
  grep -F "shown pointer=" "$log" | tail -1
  check "at the pointer at scale $scale" grep -q "shown pointer=300,$((200 - top)) " <(grep -F "shown pointer=" "$log" | tail -1)
  check "drawn with $side pixels a side" grep -q "picture side=$side\$" <(grep -F "picture side=" "$log" | tail -1)
  shot "scale-$wanted"
  tap 1
  "$bin/whirl" --release
  sleep 2
done
if [ "$desktop" = kde ]; then
  kscreen-doctor output.Virtual-0.scale.1 output.Virtual-1.position.1280,0 2>&1 | head -5
else
  python3 "$ci/scale.py" 1 > /dev/null
  send size 1280 800
fi
sleep 4
calm

if [ "$desktop" = kde ]; then
echo "== the second screen"
  move 1680 300
  opened=$(count "painted session=")
  "$bin/whirl" --open
  check "opens on the second screen" seen "painted session=" $((opened + 1))
  sleep 1
  grep -F "shown pointer=" "$log" | tail -1
  check "at the pointer there" grep -q "shown pointer=400,$((300 - top)) \|shown pointer=400,300 " <(grep -F "shown pointer=" "$log" | tail -1)
  tap 1
  "$bin/whirl" --release
  sleep 2
fi
