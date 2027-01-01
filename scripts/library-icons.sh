#!/usr/bin/env bash
# Writes the icon drawings from a checkout of the project's icon library: the still picture of every
# icon that is not a logo (apps and sites bring their own), in three line weights: thin, line and
# bold, rounded, tone normal.
# Usage, from the repo root: scripts/library-icons.sh <library folder>
set -euo pipefail
export LC_ALL=C

# The library's commit the tables are written from.
pin=178e00222
library=${1:?usage: scripts/library-icons.sh <library folder>}
at=$(git -C "$library" rev-parse --short=9 HEAD)
[[ $at == "$pin" ]] || { echo "the library is at $at, not $pin" >&2; exit 1; }
paths=crates/app/src/library_icons.rs
names=crates/core/src/library_names.rs

# Which icons, and their search words, is the list in crates/core/src/library_names.rs, kept by hand:
# a new icon of the library joins by adding its line there.
mapfile -t icons < <(sed -n 's/^    ("\([a-z0-9-]*\)", .*/\1/p' "$names" | sort)
((${#icons[@]})) || { echo "$names: no icon names" >&2; exit 1; }
files=()
for name in "${icons[@]}"; do
  for style in thin-rounded line-rounded bold-rounded; do
    file=$library/icons/$name/$name-$style-normal.svg
    [[ -f $file ]] || { echo "$name: the library has no $name-$style-normal.svg" >&2; exit 1; }
    files+=("$file")
  done
done

awk -v paths="$paths" -v pin="$pin" '
function die(why) { print FILENAME ": " why > "/dev/stderr"; failed = 1; exit 1 }

# The drawings: collected per icon.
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
    if (d !~ /^M[MmLlHhVvQqTtCcSsAaZz0-9 ,.-]*$/) die("path data the table cannot hold: " d)
    if (rest == "<path stroke=\"currentColor\"/>") strokes = strokes d
    else if (rest == "<path fill=\"currentColor\" fill-rule=\"evenodd\"/>") fills = fills (fills == "" ? "" : ", ") "\"" d "\""
    else die("a path the table cannot hold: " tag)
  }
  if (depth) die("groups do not close")
  if (strokes == "" && fills == "") die("nothing to draw")
  return "(\"" strokes "\", &[" fills "])"
}

END {
  if (failed) exit 1
  print "// Written by scripts/library-icons.sh. Do not edit." > paths
  print "// From the project\047s icon library, commit " pin ", under the MIT licence: see" > paths
  print "// THIRD-PARTY-NOTICES.txt." > paths
  print "\n/// In the order of `whirl_core::library_names::LIBRARY`, thin, normal and bold: the lines, with round" > paths
  print "/// ends, and the shapes filled by the even-odd rule. On a 24 x 24 grid." > paths
  print "#[rustfmt::skip]" > paths
  print "pub static DRAWINGS: [[(&str, &[&str]); 3]; whirl_core::library_names::LIBRARY.len()] = [" > paths
  for (i = 1; i <= count; i++) {
    print "    // " order[i] "\n    [" > paths
    for (w = 0; w < 3; w++) {
      if (!((order[i], w) in svg)) die(order[i] ": a weight is missing")
      print "        " read_svg(order[i], w) "," > paths
    }
    print "    ]," > paths
  }
  print "];" > paths
  print count " icons; hidden groups " groups+0 ", their paths " hidden_paths+0 ", groups inside them " nested+0
}
' "${files[@]}"
