#!/usr/bin/env bash
# Starts the Linux app on KWin or on GNOME Shell without a screen, drives it and checks its log.
# Run it under `dbus-run-session`, with a system bus:
#   crates/desktop/ci/desktops.sh kde|gnome <dir with whirl> <dir for the log> [input program]
set -uo pipefail
desktop=$1
bin=$(cd "$2" && pwd)
ci=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$3"
out=$(cd "$3" && pwd)
input=${4:-}
work=$(mktemp -d)
export HOME=$work/home XDG_CONFIG_HOME=$work/home/config XDG_DATA_HOME=$work/home/data
export XDG_RUNTIME_DIR=$work/run NO_AT_BRIDGE=1 LIBGL_ALWAYS_SOFTWARE=1
mkdir -p "$XDG_RUNTIME_DIR" "$XDG_DATA_HOME/applications"
chmod 700 "$XDG_RUNTIME_DIR"
unset DISPLAY WAYLAND_DISPLAY WHIRL_BACKEND SWAYSOCK
# Where X servers put their sockets: a container has no such folder, and KWin needs it.
mkdir -p /tmp/.X11-unix && chmod 1777 /tmp/.X11-unix
printf '[Desktop Entry]\nType=Application\nName=Whirl\nExec=%s\n' "$bin/whirl" \
  > "$XDG_DATA_HOME/applications/io.github.akshit-bansal11.whirl.desktop"
log=$XDG_DATA_HOME/whirl/logs/whirl.log
config=$XDG_CONFIG_HOME/whirl/config.json
failed=0
mkfifo "$work/input"

if [ "$desktop" = kde ]; then
  export XDG_CURRENT_DESKTOP=KDE XDG_SESSION_TYPE=wayland KDE_FULL_SESSION=true KDE_SESSION_VERSION=6
  export KWIN_WAYLAND_NO_PERMISSION_CHECKS=1 KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1
  KWIN_COMPOSE=Q kwin_wayland --xwayland --virtual --output-count 2 --width 1280 --height 800 --socket wayland-1 > "$out/compositor.log" 2>&1 &
  sleep 6
  export WAYLAND_DISPLAY=wayland-1
  dbus-update-activation-environment WAYLAND_DISPLAY XDG_CURRENT_DESKTOP XDG_SESSION_TYPE XDG_RUNTIME_DIR XDG_DATA_HOME KDE_FULL_SESSION KDE_SESSION_VERSION
  /usr/libexec/kglobalacceld > "$out/kglobalaccel.log" 2>&1 &
  kded6 > "$out/kded.log" 2>&1 &
  sleep 3
  "$input" fake < "$work/input" > "$out/input.log" 2>&1 &
else
  export XDG_CURRENT_DESKTOP=GNOME XDG_SESSION_TYPE=wayland
  python3 -m dbusmock --system --template logind > "$out/logind.log" 2>&1 &
  sleep 2
  dbus-update-activation-environment WAYLAND_DISPLAY=wayland-1 XDG_CURRENT_DESKTOP XDG_SESSION_TYPE XDG_RUNTIME_DIR XDG_DATA_HOME GDK_BACKEND=wayland
  gsettings set org.gnome.desktop.interface enable-hot-corners false
  gsettings set org.gnome.mutter experimental-features "['scale-monitor-framebuffer']"
  gnome-shell --headless --unsafe-mode --virtual-monitor 1280x800 --wayland-display wayland-1 > "$out/compositor.log" 2>&1 &
  sleep 25
  export WAYLAND_DISPLAY=wayland-1
  dbus-update-activation-environment WAYLAND_DISPLAY XDG_CURRENT_DESKTOP XDG_SESSION_TYPE XDG_RUNTIME_DIR
  python3 "$ci/mutter.py" < "$work/input" > "$out/input.log" 2>&1 &
fi
exec 9> "$work/input"
sleep 3
# The settings are an X11 window: through XWayland.
socket=$(ls /tmp/.X11-unix 2> /dev/null | head -1)
export DISPLAY=:${socket#X}
auth=$(find "$XDG_RUNTIME_DIR" -name 'xauth_*' -o -name '.mutter-Xwaylandauth.*' | head -1)
[ -n "$auth" ] && export XAUTHORITY=$auth
# What the X server itself was started with counts, where it is already running.
for p in /proc/[0-9]*; do
  [ "$(cat "$p/comm" 2> /dev/null)" = Xwayland ] || continue
  args=$(tr "\0" " " < "$p/cmdline")
  echo "Xwayland: $args"
  [[ $args =~ \ (:[0-9]+)\  ]] && export DISPLAY=${BASH_REMATCH[1]}
  [[ $args =~ -auth\ ([^ ]+) ]] && export XAUTHORITY=${BASH_REMATCH[1]}
done
echo "DISPLAY=$DISPLAY XAUTHORITY=${XAUTHORITY:-}"
# Mutter loses the first key of a new virtual keyboard: give it one that does nothing.
if [ "$desktop" = gnome ]; then echo "kd 42" >&9; echo "ku 42" >&9; sleep 1; fi

seen() {
  for _ in $(seq 40); do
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
send() { echo "$*" >&9; sleep 0.1; }
move() { send move "$1" "$2"; sleep 0.3; }
click() { send down; send up; }
# evdev numbers: Escape 1, A 30, Alt 56, Q 16.
tap() { send kd "$1"; send ku "$1"; }
shortcut_down() { send kd 56; send kd 16; }
shortcut_up() { send ku 16; send ku 56; }
shot() { # KWin refuses a picture under software drawing.
  [ "$desktop" = gnome ] && python3 "$ci/screen.py" "$out/$1.png"
}
where() {
  grep -F 'state session=' "$log" | tail -1 | sed 's/.*at=\[//; s/\].*//' | tr ';' '\n' |
    grep -m1 "^${1:-.*}@" | sed 's/.*@//; s/,/ /'
}
onto() {
  local x y
  read -r x y <<< "$(where "$1")"
  [ -n "${x:-}" ] || return 1
  # Under GNOME the window starts below the top bar, and places in the log are the window's.
  move $((x - 3)) $((y + top))
  move "$x" $((y + top))
}
# GNOME starts in its overview of all windows, and a virtual mouse or key can bring it back.
calm() {
  [ "$desktop" = gnome ] || return 0
  gdbus call --session --dest org.gnome.Shell --object-path /org/gnome/Shell \
    --method org.freedesktop.DBus.Properties.Set org.gnome.Shell OverviewActive "<false>" > /dev/null
  sleep 2
}
calm

printf '#!/bin/sh\ntouch %s/opened\n' "$work" > "$work/open.sh"
chmod +x "$work/open.sh"
DBUS_SESSION_BUS_ADDRESS=disabled: "$bin/whirl" &
pid=$!
seen "ready"
kill "$pid"
wait "$pid" 2> /dev/null
mv "$log" "$out/first.log"
jq --arg target "$work/open.sh" '.pick = "quick" | .sets[0].slots |=
  ((map(.label?) | index("Snip") // length) as $at | .[$at] =
  {id: "snip", label: "Snip", icon: "Scan", body: {action: {kind: "open", target: $target}}})' \
  "$config" > "$config.new" && mv "$config.new" "$config"
jq '(.sets[0].slots[] | select(.label? == "Folders")) |=
  {id: "type", label: "Type", icon: "Play", body: {action: {kind: "paste", text: "hé ✓"}}}' \
  "$config" > "$config.new" && mv "$config.new" "$config"
jq '(.sets[0].slots[] | select(.label? == "System")) |=
  {id: "clip", label: "Clip", icon: "Play", body: {action: {kind: "convert", source: "clipboardFiles"}}}' \
  "$config" > "$config.new" && mv "$config.new" "$config"


"$bin/whirl" &
pid=$!
check "starts" seen "ready"
check "on the Wayland backend by itself" seen "backend=wayland"
echo "== the shortcut, by the portal"
typed() { # <what the field holds after one more "a">
  tap 30
  for _ in $(seq 20); do
    [ "$(cat "$work/front.text" 2> /dev/null)" = "$1" ] && return 0
    sleep 0.25
  done
  echo "field holds: $(cat "$work/front.text" 2> /dev/null)"
  return 1
}
# The desktop asks the person first: KDE takes Return, GNOME has an Add button at this place.
for _ in $(seq 6); do
  sleep 4
  grep -qE "shortcut bound|no shortcut from" "$log" && break
  if [ "$desktop" = gnome ]; then
    calm
    shot asked
    move 841 331
    click
  else
    tap 28
  fi
done
check "the portal binds it" seen "shortcut bound by the portal"
grep -F "shortcut bound" "$log"
shot bound
calm
# A program in front, to see that it gets the keyboard back.
GDK_BACKEND=wayland python3 "$ci/target.py" front "$work/front" > "$out/target.log" 2>&1 &
front=$!
sleep 4
calm
check "the program in front takes keys" typed a

# Where the window starts: 0, or below GNOME's top bar.
top=0
move 640 400
"$bin/whirl" --open
check "opens by the command" seen "painted session=1"
sleep 1
shot open
line=$(grep -F "shown pointer=" "$log" | tail -1)
echo "$line"
y=${line##*shown pointer=*,}
top=$((400 - ${y%% *}))
echo "window starts at y=$top"
tap 1
check "Escape closes" seen "close reason=esc"
sleep 1
check "the keyboard is back" typed aa

move 400 300
"$bin/whirl" --open
check "opens at the resting pointer" seen "shown pointer=400,$((300 - top)) "
sleep 1
shot pointer
check "the slice is there" onto Snip
sleep 0.5
"$bin/whirl" --release
check "letting go runs it" seen "run kind=open"
sleep 2
check "it opened the script" test -f "$work/opened"

echo "== the shortcut held"
mv "$work/opened" "$work/opened.first" 2> /dev/null
move 500 350
before=$(count "painted session=")
shortcut_down
check "the keys open it" seen "painted session=" $((before + 1))
sleep 0.7
check "the slice is there again" onto Snip
sleep 0.5
shortcut_up
check "letting them go runs it" seen "run kind=open" 2

typing=portal
# The desktop asks once whether Whirl may type.
ask_typing() {
  shot typing-asked
  if [ "$desktop" = kde ]; then
    tap 28
  else
    # "Allow Remote Interaction", then "Share".
    move 885 323
    click
    sleep 1
    move 925 189
    click
  fi
  sleep 3
}
. "$ci/wayland-files.sh"
. "$ci/wayland-typing.sh"
. "$ci/wayland-screens.sh"

echo "== tray and second start"
grep -E "tray registered|no tray" "$log" | tail -1
timeout 10 "$bin/whirl"
check "a second start reaches it" seen "settings asked"
check "the settings open by XWayland" seen "settings open ms="
sleep 1
shot note
tap 1
awk '/^VmRSS/ {printf "idle rss MB=%.1f\n", $2/1024}' "/proc/$pid/status"
check "still running" kill -0 "$pid"

cp "$log" "$out/whirl.log"
kill "$pid" "$front" 2> /dev/null
echo "::group::log"
cat "$log"
echo "::endgroup::"
echo "::group::compositor"
tail -n 40 "$out/compositor.log"
echo "::endgroup::"
exit $failed
