#!/usr/bin/env bash
# Writes the library icon tables from a folder that holds <name>/line-rounded-normal.svg.
# Usage, from the repo root: scripts/library-icons.sh <folder>
set -euo pipefail
export LC_ALL=C

folder=${1:?usage: scripts/library-icons.sh <folder of SVGs>}
paths=crates/app/src/library_icons.rs
names=crates/core/src/library_names.rs

# Words a person might search for, beside the name itself.
words() {
  case $1 in
    add-app) echo "new plus" ;;
    alert | warning) echo "attention danger" ;;
    arrow) echo "direction" ;;
    bell | notification) echo "alarm reminder" ;;
    bolt) echo "lightning power fast" ;;
    book | docs) echo "read manual" ;;
    bulb) echo "idea light" ;;
    clock) echo "time" ;;
    close) echo "exit cancel x" ;;
    code | terminal) echo "developer console" ;;
    cpu) echo "processor chip" ;;
    eye | eye-off) echo "view show hide" ;;
    floating | grip) echo "move drag" ;;
    gear | settings | sliders) echo "options preferences" ;;
    globe) echo "web internet world" ;;
    home) echo "house start" ;;
    link) echo "url chain" ;;
    location | pin) echo "map place" ;;
    macro) echo "record automation" ;;
    mail) echo "email envelope" ;;
    message) echo "chat talk" ;;
    mic-off | microphone) echo "audio voice record" ;;
    monitor | displays) echo "screen" ;;
    moon) echo "night dark sleep" ;;
    next | previous) echo "skip track media" ;;
    paperclip) echo "attach file" ;;
    plug) echo "power charger" ;;
    refresh) echo "reload sync" ;;
    search) echo "find magnifier" ;;
    send) echo "share plane" ;;
    shield | shield-check) echo "security protect" ;;
    speaker | volume-up | volume-down | volume-mute | volume-keys) echo "sound audio" ;;
    swap) echo "switch exchange" ;;
    tag) echo "label" ;;
    trash) echo "delete bin remove" ;;
    undo) echo "back revert" ;;
    webcam | camera) echo "photo video" ;;
    wifi) echo "network wireless" ;;
  esac
}

count=0
table=""
list=""
for svg in "$folder"/*/line-rounded-normal.svg; do
  name=$(basename "$(dirname "$svg")")
  text=$(tr -d '\r\n' < "$svg")
  # The table holds no more than this, so anything else must not pass unseen.
  [[ $text == *'viewBox="0 0 24 24"'* && $text == *'stroke-width="1.5"'* ]] || { echo "$name: another grid or width" >&2; exit 1; }
  lines=""
  fills=""
  while IFS= read -r path; do
    d=${path#* d=\"}
    d=${d%%\"*}
    case ${path// d=\"$d\"/} in
      '<path stroke="currentColor"/>') lines+=$d ;;
      '<path fill="currentColor" fill-rule="evenodd"/>') fills+="\"$d\", " ;;
      *) echo "$name: a path the table cannot hold: $path" >&2; exit 1 ;;
    esac
  done < <(grep -o '<[a-z][^>]*>' <<< "$text" | grep -v '^<svg')
  table+="    // $name"$'\n'"    (\"$lines\", &[${fills%, }]),"$'\n'
  list+="    (\"$name\", \"$(words "$name")\"),"$'\n'
  count=$((count + 1))
done

{
  echo "// Written by scripts/library-icons.sh. Do not edit."
  echo "// Some of these drawings are derived from Lucide: see THIRD-PARTY-NOTICES.txt."
  echo
  echo "/// In the order of \`whirl_core::library_names::LIBRARY\`: the strokes, 1.5 wide with round"
  echo "/// ends, and the shapes filled by the even-odd rule. On a 24 x 24 grid."
  echo "#[rustfmt::skip]"
  echo "pub static DRAWINGS: [(&str, &[&str]); whirl_core::library_names::LIBRARY.len()] = ["
  printf '%s' "$table"
  echo "];"
} > "$paths"

{
  echo "// Written by scripts/library-icons.sh. Do not edit."
  echo
  echo "/// The library icons, stored as \`lib:<name>\`: the name and more words to search for."
  echo "#[rustfmt::skip]"
  echo "pub const LIBRARY: [(&str, &str); $count] = ["
  printf '%s' "$list"
  echo "];"
} > "$names"
echo "$count icons"
