#!/usr/bin/env bash
# Installs a package as a person does, starts Whirl from its menu entry, opens the wheel, upgrades
# it while it runs, converts and removes it.
#   dbus-run-session -- bash scripts/linux/check.sh <.deb, .rpm or .tar.gz>
# For a runner or a container: it installs and removes packages and takes the pointer and keyboard.
# Needs Xvfb, openbox, xdotool, gtk-launch, python3 and pgrep.
set -uo pipefail
pkg=$(realpath "$1")
id=io.github.akshit-bansal11.whirl
work=$(mktemp -d)
export HOME=$work/home
export XDG_CONFIG_HOME=$HOME/.config XDG_DATA_HOME=$HOME/.local/share XDG_RUNTIME_DIR=$work/run
export DISPLAY=:98 NO_AT_BRIDGE=1
mkdir -p "$HOME" "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"
log=$XDG_DATA_HOME/whirl/logs/whirl.log
failed=0
sudo=
[ "$(id -u)" = 0 ] || sudo=sudo

check() { # <name> <command...>
  local name=$1
  shift
  if "$@"; then echo "PASS $name"; else echo "FAIL $name"; failed=1; fi
}
# Waits up to 20 s for the log to hold the text $1 at least $2 times.
seen() {
  for _ in $(seq 80); do
    [ "$(grep -cF -- "$1" "$log" 2>/dev/null)" -ge "${2:-1}" ] 2>/dev/null && return 0
    sleep 0.25
  done
  return 1
}

case $pkg in
  *.deb | *.rpm)
    dir=/usr/lib/whirl
    command=/usr/bin/whirl
    ;;
  *.tar.gz)
    dir=$HOME/.local/lib/whirl
    command=$HOME/.local/bin/whirl
    mkdir "$work/unpacked"
    tar -xzf "$pkg" -C "$work/unpacked"
    installer=("$work"/unpacked/*/install.sh)
    ;;
esac

# Weak dependencies are left out, so that only the declared needs are there.
case $pkg in
  *.deb) $sudo apt-get install -y --no-install-recommends "$pkg" || exit 1 ;;
  *.rpm) $sudo dnf install -y --setopt=install_weak_deps=False "$pkg" || exit 1 ;;
  *) (cd / && sh "${installer[0]}") || exit 1 ;;
esac
case $pkg in
  *.deb) mapfile -t installed < <(dpkg -L whirl) ;;
  *.rpm) mapfile -t installed < <(rpm -ql whirl) ;;
  *) mapfile -t installed < <(find "$HOME/.local" ! -type d) ;;
esac
check "the command is the program" test "$(readlink -f "$command")" = "$(readlink -f "$dir")/whirl"
for program in whirl whirl-convert whirl-media; do
  check "$program finds its libraries" bash -c "! ldd '$dir/$program' | grep 'not found'"
done

Xvfb "$DISPLAY" -screen 0 1280x800x24 > "$work/xvfb.log" 2>&1 &
xvfb=$!
sleep 2
openbox > /dev/null 2>&1 &
wm=$!
sleep 2

gtk-launch "$id" > "$work/launch.log" 2>&1
check "starts from the menu entry" seen "ready"
pid=$(pgrep -x whirl | head -n 1)
sleep 3
xdotool mousemove 400 300 keydown alt keydown q
check "the shortcut opens the wheel" seen "painted session=1"
sleep 1
xdotool key Escape keyup q keyup alt
check "Escape closes it" seen "close reason=esc"
timeout 10 "$command"
check "a second start leaves" test $? -eq 0
check "and the running one is asked for settings" seen "settings asked"

# The same package again, over the running program: every file is replaced.
before=$(stat -c %i "$dir/whirl")
case $pkg in
  *.deb) $sudo dpkg -i "$pkg" ;;
  # Not the bare `rpm`: its newest version refuses an unsigned file.
  *.rpm) $sudo dnf reinstall -y --setopt=install_weak_deps=False "$pkg" ;;
  *) sh "${installer[0]}" ;;
esac
check "an upgrade replaces the program" test "$(stat -c %i "$dir/whirl")" != "$before"
check "the running one goes on" kill -0 "$pid"
timeout 10 "$command"
check "a second start still leaves" test $? -eq 0
check "and still reaches the running one" seen "settings asked" 2
kill "$pid"
sleep 2
ready=$(grep -cF ready "$log")
gtk-launch "$id" > "$work/launch.log" 2>&1
check "the new program starts from the menu entry" seen "ready" $((ready + 1))

python3 -I - "$work/tone.wav" <<'PY'
import sys, wave

with wave.open(sys.argv[1], "wb") as out:
    out.setnchannels(1)
    out.setsampwidth(2)
    out.setframerate(44100)
    out.writeframes(bytes(range(256)) * 344)
PY
mkdir "$work/out"
echo '{}' | "$dir/whirl-convert" run --to mp3 --out "$work/out" -- "$work/tone.wav"
check "converts a sound to MP3" test -n "$(find "$work/out" -name '*.mp3' -size +1k)"

pkill -x whirl
sleep 2
echo "== sizes"
echo "package: $(stat -c %s "$pkg") bytes $(basename "$pkg")"
bytes=0
for file in "${installed[@]}"; do
  if [ -f "$file" ] && [ ! -L "$file" ]; then bytes=$((bytes + $(stat -c %s "$file"))); fi
done
echo "installed: $bytes bytes"

case $pkg in
  *.deb) $sudo apt-get remove -y whirl ;;
  *.rpm) $sudo dnf remove -y whirl ;;
  *) sh "${installer[0]}" --uninstall ;;
esac
left=0
for file in "${installed[@]}"; do
  # Shared folders stay; no file or link of the package does.
  if [ -L "$file" ] || [ -f "$file" ]; then
    echo "left: $file"
    left=1
  fi
done
check "removing leaves no file of the package" test "$left" = 0
check "nor its folder" test ! -e "$dir"
check "and keeps the settings" test -f "$XDG_CONFIG_HOME/whirl/config.json"

kill "$wm" "$xvfb" 2> /dev/null
cat "$log"
exit $failed
