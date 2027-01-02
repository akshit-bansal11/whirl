#!/usr/bin/env bash
# Tries scripts/changes.sh, and checks dependabot.yml against the pinned crates. Run by CI from the
# repo root.
set -euo pipefail

sh="$PWD/scripts/changes.sh"
failed=0

# Every crate pinned with "=" is one Dependabot is told to leave alone.
pinned=$(git ls-files -z '*Cargo.toml' | xargs -0 sed -nE 's/^([A-Za-z0-9_-]+) *=.*"=[0-9].*/\1/p')
for crate in $pinned; do
  if grep -q "dependency-name: $crate\$" .github/dependabot.yml; then
    echo "ok: $crate is ignored"
  else
    echo "::error::$crate is pinned but dependabot.yml does not ignore it"
    failed=1
  fi
done

# <what> <output line> <workflow name> <base>
expect() {
  local out
  out=$(WORKFLOW=$3 GITHUB_HEAD_REF="${HEAD_REF:-}" GITHUB_REF_NAME=x bash "$sh" "$4")
  if grep -qx "$2" <<<"$out"; then
    echo "ok: $1"
  else
    echo "::error::$1: no $2"
    failed=1
  fi
}

cd "$(mktemp -d)"
git init -q -b main
commit() { git add -A && git -c user.name=t -c user.email=t@example.com commit -q -m "$1"; }
mkdir src-tauri docs
echo text > src-tauri/a.rs
commit one
one=$(git rev-parse HEAD)
git mv src-tauri/a.rs docs/a.rs
commit moved
moved=$(git rev-parse HEAD)
expect "a file moved away counts where it was" shell=true CI "$one"
expect "nothing else is on" site=false CI "$one"
mkdir installer
echo text > 'installer/é.nsi'
commit name
expect "a name that is not ASCII" build=true CI "$moved"
expect "a release turns everything on" site=true Release HEAD
HEAD_REF=dev expect "dev turns everything on" site=true CI HEAD
mkdir -p crates/desktop
echo text > crates/desktop/a.rs
commit desktop
expect "the desktop app does not run the Windows programs" smoke=false CI HEAD~1
expect "the desktop app does run its own jobs" linux=true CI HEAD~1
# A file of its own for each rule: <what> <path> <the parts that are on>. All others are off.
only() {
  local what=$1 path=$2 want="$3" out got
  mkdir -p "$(dirname "$path")"
  echo "$what" >> "$path"
  commit "$what"
  out=$(WORKFLOW=CI GITHUB_HEAD_REF="" GITHUB_REF_NAME=x bash "$sh" HEAD~1)
  got=$(sed -n "s/=true$//p" <<<"$out" | tr "\n" " ")
  if [ "${got% }" = "$want" ]; then
    echo "ok: $what"
  else
    echo "::error::$what: on are \"${got% }\", not \"$want\""
    failed=1
  fi
}
only "the Linux app" crates/desktop/src/linux/x11/a.rs "linux"
only "the Linux drive" crates/desktop/ci/x11.sh "linux"
only "Linux packaging" scripts/linux/a.sh "linpack"
only "the macOS app" crates/desktop/src/mac/a.rs "mac"
only "the macOS drive" crates/desktop/ci/drive.sh "mac macpack"
only "macOS packaging" scripts/mac/a.sh "macpack"
only "what both desktop apps share" crates/desktop/src/single.rs "linux mac"
only "the desktop manifest" crates/desktop/Cargo.toml "linux mac audit"
only "upscaling" e2e/upscale-a.ps1 "upscale smoke"
only "the converter" crates/convert/src/a.rs "core linux mac shell convert intel smoke"
only "the media build" media-build/a.sh "convert intel macpack linpack"
only "the site's host" vercel.json "site"
only "a shared crate" crates/app/src/a.rs "core linux mac shell site smoke"
mkdir -p crates/desktop/src/linux crates/desktop/src/mac scripts/mac src-tauri
echo mixed >> crates/desktop/src/linux/b.rs
echo mixed >> crates/desktop/src/mac/b.rs
echo mixed >> scripts/mac/b.sh
only "a mixed change" src-tauri/b.rs "linux mac shell smoke macpack"
echo text > something-new
commit unknown
expect "a file nothing knows turns everything on" site=true CI HEAD~1

exit "$failed"
