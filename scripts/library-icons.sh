#!/usr/bin/env bash
# Writes the icon tables from a checkout of the project's icon library: the still picture of every
# icon that is not a logo (apps and sites bring their own), in three line weights: thin, line and
# bold, rounded, tone normal.
# Usage, from the repo root: scripts/library-icons.sh <library folder>
set -euo pipefail
export LC_ALL=C

# The library's commit the tables are written from.
pin=5f9ac30
library=${1:?usage: scripts/library-icons.sh <library folder>}
at=$(git -C "$library" rev-parse --short=7 HEAD)
[[ $at == "$pin" ]] || { echo "the library is at $at, not $pin" >&2; exit 1; }
paths=crates/app/src/library_icons.rs
names=crates/core/src/library_names.rs

mapfile -t icons < <(awk -F'|' '!/^#/ && NF > 1 && $2 !~ / logos$/ { print $1 }' "$library/icon-list.txt" | sort)
files=()
for name in "${icons[@]}"; do
  for style in thin-rounded line-rounded bold-rounded; do
    files+=("$library/icons/$name/$name-$style-normal.svg")
  done
done

awk -v paths="$paths" -v names="$names" -v pin="$pin" '
function die(why) { print FILENAME ": " why > "/dev/stderr"; failed = 1; exit 1 }

# The drawings: collected per icon.
FILENAME ~ /\.js$/ { sub(/\r$/, ""); source = source $0 " "; next }
{
  sub(/\r$/, "")
  if (FNR == 1) {
    name = FILENAME; sub(/.*\//, "", name)
    if (!match(name, /-(thin|line|bold)-rounded-normal\.svg$/)) die("another style")
    kind = substr(name, RSTART + 1, 4)
    name = substr(name, 1, RSTART - 1)
    weight = kind == "thin" ? 0 : kind == "line" ? 1 : 2
    if (weight == 1) order[++count] = name
  }
  svg[name, weight] = svg[name, weight] $0
}

# Only what this style is known to hold is read: <g> groups and <path> leaves.
function read_svg(name, weight,    width, text, tag, rest, d, depth, hidden, inside, strokes, fills) {
  text = svg[name, weight]
  width = weight == 0 ? "1" : weight == 1 ? "1\\.5" : "2\\.5"
  FILENAME = name " " weight
  if (text !~ /^<svg [^>]*viewBox="0 0 24 24"/ || text !~ ("^<svg [^>]*stroke-width=\"" width "\"")) die("another grid or width")
  sub(/^<svg [^>]*>/, "", text)
  if (!sub(/<\/svg>[ \t]*$/, "", text)) die("no end")
  sub(/<style>.*<\/style>/, "", text)
  depth = 0; hidden = 0; strokes = ""; fills = ""
  while (length(text)) {
    if (!match(text, /^<[^>]*>/)) die("text between elements")
    tag = substr(text, 1, RLENGTH)
    text = substr(text, RLENGTH + 1)
    if (tag == "</g>") {
      if (hidden == depth) hidden = 0
      depth--
      continue
    }
    rest = tag
    sub(/ class="[^"]*"/, "", rest)
    if (rest ~ /^<g[ >]/) {
      depth++
      if (rest == "<g opacity=\"0\">") { if (!hidden) { hidden = depth; groups++ } else nested++ }
      else if (rest != "<g>") die("a group the table cannot hold: " tag)
      else if (hidden) nested++
      continue
    }
    if (!match(rest, / d="[^"]*"/)) die("an element the table cannot hold: " tag)
    d = substr(rest, RSTART + 4, RLENGTH - 5)
    rest = substr(rest, 1, RSTART - 1) substr(rest, RSTART + RLENGTH)
    if (hidden) { hidden_paths++; continue }
    if (d == "") continue  # filled only while it moves
    # Dashes of length one draw a line on in the animation; at rest it is whole.
    sub(/ pathLength="1" stroke-dasharray="1 2"/, "", rest)
    if (d !~ /^M[MmLlHhVvQqTtCcSsAaZz0-9 .-]*$/) die("path data the table cannot hold: " d)
    if (rest == "<path stroke=\"currentColor\"/>") strokes = strokes d
    else if (rest == "<path fill=\"currentColor\" fill-rule=\"evenodd\"/>") fills = fills (fills == "" ? "" : ", ") "\"" d "\""
    else die("a path the table cannot hold: " tag)
  }
  if (depth) die("groups do not close")
  if (strokes == "" && fills == "") die("nothing to draw")
  return "(\"" strokes "\", &[" fills "])"
}

# The search words are the `keys` of the drawing: the first list of six words after its name.
function words(name,    rest, found) {
  if (!match(source, "(name: |[(]|[[] *)\047" name "\047, *(does:|[\047\"`][A-Z]|-?[0-9])")) die(name ": no drawing source")
  rest = substr(source, RSTART + RLENGTH)
  if (!match(rest, /\047[a-z0-9][a-z0-9 .&+-]*(, *[a-z0-9][a-z0-9 .&+-]*)(, *[a-z0-9][a-z0-9 .&+-]*)(, *[a-z0-9][a-z0-9 .&+-]*)(, *[a-z0-9][a-z0-9 .&+-]*)(, *[a-z0-9][a-z0-9 .&+-]*)+\047/)) die(name ": no search words")
  found = substr(rest, RSTART + 1, RLENGTH - 2)
  gsub(/, */, " ", found)
  return found
}

END {
  if (failed) exit 1
  print "// Written by scripts/library-icons.sh. Do not edit." > paths
  print "// From the project\047s icon library, commit " pin ". Some of these drawings are redrawn from" > paths
  print "// Lucide: see THIRD-PARTY-NOTICES.txt." > paths
  print "\n/// In the order of `whirl_core::library_names::LIBRARY`, thin, normal and bold: the lines, with round" > paths
  print "/// ends, and the shapes filled by the even-odd rule. On a 24 x 24 grid." > paths
  print "#[rustfmt::skip]" > paths
  print "pub static DRAWINGS: [[(&str, &[&str]); 3]; whirl_core::library_names::LIBRARY.len()] = [" > paths
  print "// Written by scripts/library-icons.sh. Do not edit." > names
  print "\n/// The library icons, stored as `lib:<name>`: the name and more words to search for." > names
  print "#[rustfmt::skip]" > names
  print "pub const LIBRARY: [(&str, &str); " count "] = [" > names
  for (i = 1; i <= count; i++) {
    print "    // " order[i] "\n    [" > paths
    for (w = 0; w < 3; w++) {
      if (!((order[i], w) in svg)) die(order[i] ": a weight is missing")
      print "        " read_svg(order[i], w) "," > paths
    }
    print "    ]," > paths
    print "    (\"" order[i] "\", \"" words(order[i]) "\")," > names
  }
  print "];" > paths
  print "];" > names
  print count " icons; hidden groups " groups+0 ", their paths " hidden_paths+0 ", groups inside them " nested+0
}
' "$library"/source/*.js "${files[@]}"
