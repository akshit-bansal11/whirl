#!/usr/bin/env bash
# Tries scripts/release.sh with good and bad input. Run by CI from the repo root.
set -euo pipefail

sh="$PWD/scripts/release.sh"
tmp=$(mktemp -d)
failed=0

# pass|fail <what> <command...>
expect() {
  local want=$1 what=$2 got=pass
  shift 2
  "$@" >/dev/null 2>&1 || got=fail
  if [ "$got" = "$want" ]; then
    echo "ok: $what"
  else
    echo "::error::$what: expected $want, got $got"
    failed=1
  fi
}

cd "$tmp"
printf '[workspace.package]\nversion = "1.2.3"\n' > Cargo.toml
expect pass "the tag is the version" bash "$sh" tag v1.2.3
expect fail "another version" bash "$sh" tag v1.2.4
expect fail "no v" bash "$sh" tag 1.2.3
expect fail "a longer tag" bash "$sh" tag v1.2.3-rc.1

printf '# Changelog\n\n## [Unreleased]\n\n## [1.2.3] - 2026-01-02\n\n- A thing.\n\n## [1.2.2]\n\n- Old.\n\n## [1.2.1] - 2026-01-01\n\n[1.2.3]: https://example.com\n' > CHANGELOG.md
expect pass "a dated section" bash "$sh" notes 1.2.3
expect fail "no section" bash "$sh" notes 9.9.9
expect fail "a section with no date" bash "$sh" notes 1.2.2
expect fail "an empty section before the links" bash "$sh" notes 1.2.1
expect fail "dots are not wildcards" bash "$sh" notes 1x2x3
expect pass "an empty Unreleased for a draft" bash "$sh" notes Unreleased
expect pass "the notes are the section and no more" test "$(bash "$sh" notes 1.2.3 | tr -d '\n')" = "- A thing."

mkdir out
echo a > out/a
(cd out && sha256sum a > SHA256SUMS)
expect pass "exactly the listed files" bash "$sh" files out
echo b > out/get-nsis.ps1
expect fail "a file that is not listed" bash "$sh" files out
mv out/get-nsis.ps1 .
mv out/a .
expect fail "a listed file that is not there" bash "$sh" files out

git init -q -b main repo
cd repo
commit() { git -c user.name=t -c user.email=t@example.com commit -q --allow-empty -m "$1"; }
commit one
one=$(git rev-parse HEAD)
git switch -q -c side
commit two
two=$(git rev-parse HEAD)
expect pass "a commit on main" bash "$sh" on-main "$one" main
expect fail "a commit off main" bash "$sh" on-main "$two" main
expect fail "no such commit" bash "$sh" on-main 0123456789012345678901234567890123456789 main

expect pass "a plain title" bash "$sh" title "fix: close on Escape"
expect pass "a scope and a break" bash "$sh" title "feat(wheel)!: open twice"
expect pass "a Dependabot title" bash "$sh" title "chore(deps): bump the all group with 3 updates"
expect fail "no type" bash "$sh" title "Close on Escape"
expect fail "an unknown type" bash "$sh" title "feature: rings"
expect fail "no subject" bash "$sh" title "fix: "
expect fail "no space" bash "$sh" title "fix:close"

exit "$failed"
