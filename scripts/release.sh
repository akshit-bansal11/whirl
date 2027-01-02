#!/usr/bin/env bash
# The checks release.yml and ci.yml make, in one place so that scripts/release-test.sh can try them.
#   release.sh version                 the workspace version from Cargo.toml
#   release.sh tag <tag>               fails unless the tag is v<workspace version>
#   release.sh on-main <commit> <ref>  fails unless the commit is part of the ref
#   release.sh notes <version|Unreleased> [changelog]
#                                      prints that section; a version's must be dated and not empty
#   release.sh title <title>           fails unless it is a Conventional Commit subject
#   release.sh files <folder>          fails unless it holds exactly SHA256SUMS and what that lists
set -euo pipefail

die() {
  echo "::error::$*" >&2
  exit 1
}

version() {
  local v
  v=$(sed -nE 's/^version = "([^"]+)".*/\1/p' Cargo.toml | head -n 1)
  [ -n "$v" ] || die "Cargo.toml has no version."
  echo "$v"
}

case "${1:-}" in
  version) version ;;
  tag)
    v=$(version)
    [ "$2" = "v$v" ] || die "Tag $2 does not match version $v."
    ;;
  on-main)
    git merge-base --is-ancestor "$2" "$3" || die "Commit $2 is not on $3."
    ;;
  notes)
    file=${3:-CHANGELOG.md}
    if [ "$2" = Unreleased ]; then
      head='^## \[Unreleased\]'
    else
      head="^## \\[${2//./\\.}\\] - [0-9]{4}-[0-9]{2}-[0-9]{2}"
    fi
    grep -qE "$head" "$file" || die "$file has no dated section for $2."
    # A section ends at the next one, or at the compare links at the bottom.
    body=$(HEAD_RE="$head" awk '$0 ~ ENVIRON["HEAD_RE"] { on = 1; next } /^## / || /^\[[^]]+\]: / { on = 0 } on' "$file")
    if ! grep -q '[^[:space:]]' <<<"$body"; then
      [ "$2" = Unreleased ] || die "The section for $2 is empty."
      body="No unreleased changes."
    fi
    printf '%s\n' "$body"
    ;;
  title)
    re='^(feat|fix|build|chore|ci|docs|style|refactor|perf|test)(\([^()]+\))?!?: [^ ].*$'
    [[ $2 =~ $re ]] || die "The title is not a Conventional Commit, such as 'fix(wheel): close on Escape'."
    ;;
  files)
    [ -f "$2/SHA256SUMS" ] || die "$2 has no SHA256SUMS."
    # A line is the hash, two characters and the name.
    listed=$({ cut -c67- "$2/SHA256SUMS"; echo SHA256SUMS; } | LC_ALL=C sort)
    there=$(ls -A "$2" | LC_ALL=C sort)
    [ "$listed" = "$there" ] ||
      die "$2 is not what SHA256SUMS lists: $(diff <(echo "$listed") <(echo "$there") | grep '^[<>]' | tr '\n' ' ')"
    ;;
  *) die "Unknown command ${1:-}." ;;
esac
