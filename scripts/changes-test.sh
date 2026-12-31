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
HEAD_REF=next expect "next turns everything on" site=true CI HEAD
mkdir -p crates/desktop
echo text > crates/desktop/a.rs
commit desktop
expect "the desktop app does not run the Windows programs" smoke=false CI HEAD~1
expect "the desktop app does run its own jobs" core=true CI HEAD~1
mkdir -p scripts/linux
echo text > scripts/linux/a.sh
commit linux
expect "a Linux package file builds the Linux packages" linpack=true CI HEAD~1
expect "and not the macOS one" macpack=false CI HEAD~1
echo text > something-new
commit unknown
expect "a file nothing knows turns everything on" site=true CI HEAD~1

exit "$failed"
