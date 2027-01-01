# The actions of the everyday wheel, proven against other programs. Sourced by x11.sh, whose
# helpers it uses, while the app runs.
t=$work/t
mkdir -p "$t"
others=()
bg() {
  "$@" >> "$out/others.log" 2>&1 &
  others+=($!)
}
# A program with a text field, in front.
target() { # <class> <file prefix> [--password]
  rm -f "$2.text"
  env -u NO_AT_BRIDGE python3 "$ci/target.py" "$@" >> "$out/others.log" 2>&1 &
  others+=($!)
  for _ in $(seq 40); do
    [ -f "$2.text" ] && break
    sleep 0.25
  done
  xdotool search --sync --name "^$1\$" windowactivate --sync
  sleep 0.5
}
clear_up() {
  xdotool key Escape
  kill "${others[@]}" 2> /dev/null
  others=()
  sleep 0.7
}
# Opens the wheel in the middle of the screen, goes to the slice $1 and lets go.
pick() {
  xdotool mousemove 640 400
  local before
  before=$(count "painted session=")
  # What the wheel says from here on belongs to this pick.
  mark=$(wc -l < "$log")
  hold
  # A failed step's note may still be up: the shortcut then closes it, and a second press opens.
  if ! seen "painted session=" $((before + 1)); then
    letgo
    sleep 0.3
    hold
    seen "painted session=" $((before + 1)) || echo "no wheel"
  fi
  sleep 0.5
  local x y
  read -r x y <<< "$(where "$1")"
  if [ -n "${x:-}" ]; then
    xdotool mousemove $((x - 3)) "$y" mousemove "$x" "$y"
  else
    echo "no slice $1"
  fi
  sleep 0.3
  letgo
}
said() {
  for _ in $(seq 60); do
    tail -n +$((mark + 1)) "$log" | grep -qF -- "note=Some(\"$1" && return 0
    sleep 0.25
  done
  return 1
}
mark=0
holds() { # <file> <text>
  for _ in $(seq 40); do
    [ "$(cat "$1" 2> /dev/null)" = "$2" ] && return 0
    sleep 0.25
  done
  echo "$1 holds: $(cat "$1" 2> /dev/null)"
  return 1
}
has() { # <file> <line>
  for _ in $(seq 40); do
    grep -qxF -- "$2" "$1" 2> /dev/null && return 0
    sleep 0.25
  done
  echo "$1 holds: $(cat "$1" 2> /dev/null)"
  return 1
}
clipboard() { timeout 3 xclip -o -selection clipboard 2> /dev/null; }
copy() { printf '%s' "$1" | xclip -i -selection clipboard > /dev/null 2>&1; }
# Puts the slices `$1` (a jq array) into the everyday wheel; the app takes the file over.
slices() {
  local before
  before=$(count "config reloaded")
  jq "def s(\$label; \$action): {id: (\$label | ascii_downcase), label: \$label, icon: \"Play\", body: {action: \$action}};
    .sets[0].slots = ($1 | . + [range(8 - length) | null])" "$config" > "$config.new" && mv "$config.new" "$config"
  check "the changed settings are read" seen "config reloaded" $((before + 1))
}
cat > "$t/launch.sh" <<SH
#!/bin/sh
python3 "$ci/target.py" launched "$t/launched" &
SH
# Starts a program that is not of the launch: a session of its own.
cat > "$t/intrude.sh" <<SH
#!/bin/sh
setsid python3 "$ci/target.py" intruder "$t/intruder" &
SH
chmod +x "$t/launch.sh" "$t/intrude.sh"

echo "== paste, and the clipboard afterwards"
slices "[s(\"Paste\"; {kind: \"paste\", text: \"hello from whirl\"}),
  s(\"Keys\"; {kind: \"keys\", keys: \"Ctrl+K\"}),
  s(\"Switch\"; {kind: \"switch\", exe: \"elsewhere.exe\"}),
  s(\"Start\"; {kind: \"combo\", steps: [{kind: \"open\", target: \"$t/launch.sh\"}, {kind: \"paste\", text: \"to the new one\"}]}),
  s(\"Other\"; {kind: \"combo\", steps: [{kind: \"open\", target: \"$t/intrude.sh\"}, {kind: \"paste\", text: \"not for you\"}]}),
  s(\"Typed\"; {kind: \"combo\", steps: [{kind: \"run\", command: \"python3 $ci/target.py typed $t/typed\"}, {kind: \"paste\", text: \"to what was run\"}]})]"
target editor "$t/editor"
copy "old clip"
pick Paste
check "pastes into the window in front" holds "$t/editor.text" "hello from whirl"
sleep 1
check "the clipboard is as it was" test "$(clipboard)" = "old clip"
clear_up

target editor "$t/editor"
bg python3 "$ci/others.py" secret "s3cret"
sleep 1
check "a secret is on the clipboard" test "$(clipboard)" = "s3cret"
pick Paste
check "pastes while a secret is there" holds "$t/editor.text" "hello from whirl"
sleep 1
check "the secret is not put back" test -z "$(clipboard)"
clear_up

target editor "$t/editor" --password
pick Paste
check "no paste into a password field" said "This is a password field"
check "and nothing arrived" holds "$t/editor.text" ""
clear_up

target konsole "$t/term"
pick Paste
check "a terminal gets Ctrl+Shift+V" has "$t/term.keys" "ctrl+shift+v"
clear_up

target xterm "$t/xterm"
copy "stays"
pick Paste
check "a terminal that cannot says so" said "This terminal cannot take a paste"
check "and its clipboard is untouched" test "$(clipboard)" = "stays"
clear_up

echo "== paste keeps every form on the list, and only within the limit"
form() { timeout 5 xclip -o -selection clipboard -t "$1" 2> /dev/null; }
hold_file() { xclip -i -selection clipboard -t "$1" < "$2" > /dev/null 2>&1; }
# Pastes into an empty field and waits for the clipboard to have been dealt with.
paste_once() {
  target editor "$t/editor"
  pick Paste
  check "$1" holds "$t/editor.text" "hello from whirl"
  sleep 1
}
bg python3 "$ci/others.py" offer "UTF8_STRING=rich" "text/html=<b>rich</b>" \
  "x-special/gnome-copied-files=copy file:///a"
sleep 1
paste_once "pastes over several forms"
check "the text is back" test "$(clipboard)" = "rich"
check "and the HTML" test "$(form text/html)" = "<b>rich</b>"
check "and the copied files" test "$(form x-special/gnome-copied-files)" = "copy file:///a"
clear_up
# Larger than one piece: handed over in several.
head -c 3000000 /dev/urandom > "$t/picture"
hold_file image/png "$t/picture"
paste_once "pastes over a picture"
check "the picture is back, byte for byte" bash -c "timeout 5 xclip -o -selection clipboard -t image/png | cmp - '$t/picture'"
clear_up
head -c 9000000 /dev/urandom > "$t/huge"
hold_file image/png "$t/huge"
paste_once "pastes over what is too large to keep"
check "and leaves the pasted text" test "$(clipboard)" = "hello from whirl"
clear_up
bg python3 "$ci/others.py" offer "application/x-unlisted=z"
sleep 1
paste_once "pastes over a form that is not on the list"
check "and leaves the pasted text there too" test "$(clipboard)" = "hello from whirl"
clear_up

echo "== an app wheel, chosen by the window's class and not by its process"
before=$(count "config reloaded")
jq '.apps = [{exe: "whirltarget", set: (.sets[0] | .id = "apptest" | .name = "whirltarget")}]' \
  "$config" > "$config.new" && mv "$config.new" "$config"
check "the app wheel is read" seen "config reloaded" $((before + 1))
target Whirltarget "$t/own"
kinds=$(count "context kind=app")
xdotool mousemove 640 400
hold
check "its app wheel opens" seen "context kind=app" $((kinds + 1))
xdotool key Escape
letgo
clear_up
before=$(count "config reloaded")
jq '.apps = []' "$config" > "$config.new" && mv "$config.new" "$config"
check "and is taken out again" seen "config reloaded" $((before + 1))

echo "== keys, switch"
target editor "$t/editor"
pick Keys
check "presses the keys" has "$t/editor.keys" "ctrl+k"
clear_up
target elsewhere "$t/elsewhere"
target editor "$t/editor"
pick Switch
sleep 1
check "switches to the program" test "$(xdotool getactivewindow getwindowname)" = "elsewhere"
clear_up

echo "== typing after a start goes only to what was started"
target editor "$t/editor"
pick Start
check "types into the started program" holds "$t/launched.text" "to the new one"
pkill -f "target.py launched"
clear_up
target editor "$t/editor"
pick Typed
check "types into what a command started" holds "$t/typed.text" "to what was run"
pkill -f "target.py typed"
clear_up
target editor "$t/editor"
pick Other
check "another program that comes up gets nothing" said "Step 1 failed: The app did not come to the front"
check "its field is empty" holds "$t/intruder.text" ""
check "so is the old one" holds "$t/editor.text" ""
pkill -f "target.py intruder"
clear_up

echo "== the person's folders and the browser"
mkdir -p "$XDG_CONFIG_HOME" "$XDG_DATA_HOME/applications" "$HOME/Papiere"
echo 'XDG_DOCUMENTS_DIR="$HOME/Papiere"' > "$XDG_CONFIG_HOME/user-dirs.dirs"
printf '[Desktop Entry]\nType=Application\nName=b\nExec=%s %%u\n' "$t/browser.sh" > "$XDG_DATA_HOME/applications/standin.desktop"
printf '[Desktop Entry]\nType=Application\nName=f\nExec=%s %%u\nMimeType=inode/directory;\n' "$t/folder.sh" > "$XDG_DATA_HOME/applications/folders.desktop"
printf '[Default Applications]\nx-scheme-handler/https=standin.desktop\ninode/directory=folders.desktop\n' > "$XDG_CONFIG_HOME/mimeapps.list"
printf '#!/bin/sh\necho started >> %s/browser\n' "$t" > "$t/browser.sh"
printf '#!/bin/sh\necho "$1" >> %s/folder\n' "$t" > "$t/folder.sh"
chmod +x "$t/browser.sh" "$t/folder.sh"
# A .desktop file that hides a shell's work in its command.
printf '#!/bin/sh\nprintf "%%s\\n" "$@" > %s/args\n' "$t" > "$t/args.sh"
chmod +x "$t/args.sh"
printf '[Desktop Entry]\nType=Application\nName=h\nExec=%s "a b;touch %s/pwned" `id` %%U\n' "$t/args.sh" "$t" > "$t/hostile.desktop"
printf '[Desktop Entry]\nType=Application\nName=t\nTerminal=true\nExec=top -d "1 2"\n' > "$t/term.desktop"
slices "[s(\"Web\"; {kind: \"open\", target: \"xdg:browser\"}), s(\"Docs\"; {kind: \"open\", target: \"xdg:documents\"}),
  s(\"Hostile\"; {kind: \"open\", target: \"$t/hostile.desktop\"}), s(\"Term\"; {kind: \"open\", target: \"$t/term.desktop\"})]"
pick Web
check "opens the default browser" has "$t/browser" "started"
sleep 3
pick Docs
check "opens the documents folder by its own name" has "$t/folder" "$HOME/Papiere"
sleep 3
pick Hostile
check "runs a .desktop file's command" has "$t/args" "a b;touch $t/pwned"
check "with nothing taken apart by a shell" has "$t/args" '`id`'
sleep 1
check "and nothing else run" test ! -e "$t/pwned"
sleep 2
pick Term
check "asks the terminal for one that wants it" has "$work/terminal" "1 2"
sleep 3

echo "== every target of a new install opens"
targets=$(jq -r '.. | objects | select(.kind? == "open") | .target' "$out/first.json" | tr '\n' ' ')
check "they are the ones tried here" test "$targets" = "xdg:browser xdg:terminal ~/ xdg:download xdg:documents xdg:pictures xdg:desktop "
mkdir -p "$HOME/Downloads" "$HOME/Pictures" "$HOME/Desktop"
: > "$t/browser"
: > "$t/folder"
slices "$(jq -cn --arg targets "$targets" '$targets | split(" ") | map(select(. != "")) | to_entries | map({id: "t\(.key)", label: "t\(.key)", icon: "Play", body: {action: {kind: "open", target: .value}}})')"
opens() { # <number> <file> <line>
  pick "t$1"
  check "opens target $1" has "$2" "$3"
  sleep 3
}
opens 0 "$t/browser" started
opens 1 "$work/terminal" ""
opens 2 "$t/folder" "$HOME/"
opens 3 "$t/folder" "$HOME/Downloads"
opens 4 "$t/folder" "$HOME/Papiere"
opens 5 "$t/folder" "$HOME/Pictures"
opens 6 "$t/folder" "$HOME/Desktop"

echo "== system commands"
slices "[s(\"Play\"; {kind: \"system\", command: \"playPause\"}), s(\"Mute\"; {kind: \"system\", command: \"mute\"}),
  s(\"Lock\"; {kind: \"system\", command: \"lock\"}), s(\"Sleep\"; {kind: \"system\", command: \"sleep\"}),
  s(\"Dark\"; {kind: \"system\", command: \"darkMode\"}), s(\"Snip\"; {kind: \"snip\"}),
  s(\"Files\"; {kind: \"convert\", source: \"pick\"})]"
pick Play
check "without a player it says so" said "Not available on this system"
sleep 1
xdotool key Escape
pick Dark
check "what Linux has no way for says so" said "Not available on this system"
xdotool key Escape
pick Snip
check "no screenshot without a portal" said "Not available on this system"
xdotool key Escape
pick Files
check "no file chooser without a portal" said "No file chooser on this desktop"
xdotool key Escape
bg python3 "$ci/others.py" player "$t/player"
bg python3 "$ci/others.py" grab "$t/mute" XF86_AudioMute
printf 'name,count\none,1\n' > "$t/picked.csv"
bg python3 "$ci/others.py" portal "$t/portal" "$t/picked.csv"
sleep 2
pick Play
check "tells the player" has "$t/player" "PlayPause"
sleep 1
pick Mute
check "presses the mute key" has "$t/mute" "pressed"
sleep 1
pick Lock
check "locks through logind" has "$t/login" "Lock"
sleep 1
pick Sleep
check "sleeps through logind" has "$t/login" "Suspend"
sleep 1
pick Snip
check "asks the portal for a screenshot" grep -q "^Screenshot .*interactive" "$t/portal"

echo "== files by the chooser, and undo"
convert_picked() {
  local before
  before=$(count "convert done converted=1 failed=0")
  pick Files
  sleep 2
  local x y
  read -r x y <<< "$(where JSON)"
  # JSON has a ring of its own, which opens as the pointer rests on it.
  [ -n "${x:-}" ] && xdotool mousemove $((x - 3)) "$y" mousemove "$x" "$y"
  sleep 2
  read -r x y <<< "$(where Formatted)"
  [ -n "${x:-}" ] && xdotool mousemove $((x - 3)) "$y" mousemove "$x" "$y" sleep 0.5 click 1
  check "converts what was chosen" seen "convert done converted=1 failed=0" $((before + 1))
  sleep 2
}
tray() { gdbus call --session --dest "$item" --object-path /MenuBar --method com.canonical.dbusmenu.Event "$1" clicked "<0>" 0 > /dev/null; }
convert_picked
check "the portal gave the file" grep -q "^OpenFile .*multiple" "$t/portal"
check "a file beside it" test -f "$t/picked.json"
tray 1
sleep 1
xdotool key ctrl+z
check "Ctrl+Z takes it back" seen "undo done failed=0"
check "the file is gone" test ! -e "$t/picked.json"
check "into the desktop's trash" test -f "$XDG_DATA_HOME/Trash/files/picked.json"
xdotool key Escape
sleep 6
convert_picked
tray 2
check "the tray takes it back" seen "undo done failed=0" 2
check "the file is gone again" test ! -e "$t/picked.json"
xdotool key Escape
sleep 6

echo "== the shortcut of a changed config.json"
bg python3 "$ci/others.py" grab "$t/holder" w alt
sleep 1
mark=$(wc -l < "$log")
jq '.hotkey = "Alt+KeyW"' "$config" > "$config.new" && mv "$config.new" "$config"
check "a taken shortcut is said" said "The shortcut Alt+KeyW could not be registered"
xdotool key Escape
sleep 1
before=$(count "open mode=")
tap
check "the old one still works" seen "open mode=" $((before + 1))
xdotool key Escape
sleep 1
jq '.hotkey = "Alt+KeyE"' "$config" > "$config.new" && mv "$config.new" "$config"
sleep 2
before=$(count "open mode=")
xdotool keydown alt keydown e sleep 0.1 keyup e keyup alt
check "a new one is taken over without a restart" seen "open mode=" $((before + 1))
xdotool key Escape
sleep 1
jq '.hotkey = "Alt+KeyQ"' "$config" > "$config.new" && mv "$config.new" "$config"
sleep 2

echo "== two monitors, and a larger text scale"
xrandr --setmonitor left 640/170x800/210+0+0 screen
xrandr --setmonitor right 640/170x800/210+640+0 none
xrandr --listmonitors
xdotool mousemove 660 400
hold
check "stays on the pointer's monitor, right" seen "shown pointer=660,400 x=640 y=140 size=520"
xdotool key Escape
letgo
sleep 1
xdotool mousemove 620 400
hold
check "and on the left one" seen "shown pointer=620,400 x=120 y=140 size=520"
xdotool key Escape
letgo
sleep 1
xrandr --delmonitor left
xrandr --delmonitor right
echo 'Xft.dpi: 144' | xrdb -merge
xdotool mousemove 640 400
hold
check "is one and a half times as large at 144 dpi" seen "shown pointer=640,400 x=250 y=10 size=780"
sleep 1
shot scaled
xdotool key Escape
letgo
echo 'Xft.dpi: 96' | xrdb -merge
clear_up
cp "$t"/{portal,player,login,holder,mute} "$out/" 2> /dev/null
