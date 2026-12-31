#!/usr/bin/env bash
# Which parts of CI a change needs, as name=true|false lines. Usage: changes.sh <base commit>
# WORKFLOW is the running workflow's name: any but CI (a release calls ci.yml as its gate) turns
# every part on, as do next, main and a file no pattern knows.
set -euo pipefail

# Plain names for non-ASCII files, and both names of a moved one.
if ! files=$(git -c core.quotePath=off diff --no-renames --name-only "${1:-}" HEAD 2>/dev/null); then
  files=$(git -c core.quotePath=off ls-files)
fi

# Every part runs on next and main, and for a file that nothing below knows.
known='^(crates/(app|convert|core|desktop|render|shell-test)/|src-tauri/|media-build/|installer/|e2e/|site/|assets/brand/|docs/|scripts/|\.cargo/|\.github/|Cargo\.|deny\.toml|rust-toolchain|about\.(toml|hbs)$|LICENSE|[^/]*\.md$)'
all=false
case " ${GITHUB_HEAD_REF:-} ${GITHUB_REF_NAME:-} " in *' next '* | *' main '*) all=true ;; esac
if [ "${WORKFLOW:-CI}" != CI ] || grep -qvE "$known|^$" <<<"$files"; then
  all=true
fi

has() {
  if [ "$all" = true ] || grep -qE "$2" <<<"$files"; then
    echo "$1=true"
  else
    echo "$1=false"
  fi
}

has core '^(crates/|Cargo\.|deny\.toml|rust-toolchain|scripts/changes|\.github/workflows/ci\.yml)'
has shell '^(src-tauri/|crates/|installer/|e2e/(shell-drive|tap|drag)|\.cargo/|Cargo\.|rust-toolchain|\.github/workflows/ci\.yml)'
has convert '^(crates/convert/|media-build/|crates/app/src/icons\.rs|crates/render/src/itemize\.rs|Cargo\.|rust-toolchain|\.github/workflows/(ci|media|media-unix)\.yml)'
has upscale '^(crates/core/src/(addons|upscale)\.rs|crates/convert/src/(addon|picture/upscale)|e2e/upscale|\.github/workflows/ci\.yml)'
has site '^(site/|assets/brand/|\.github/workflows/(ci|site|site-deploy)\.yml)'
# The Windows programs do not depend on crates/desktop.
has smoke '^(src-tauri/|crates/(app|convert|core|render|shell-test)/|installer/|e2e/|\.cargo/|Cargo\.|rust-toolchain|\.github/workflows/(ci|smoke)\.yml)'
# The installer: ci.yml builds it for these.
has build '^(installer/|about\.toml|about\.hbs|scripts/notices\.ps1|scripts/licences/|\.github/workflows/(build|release)\.yml)'
# The macOS package.
has macpack '^(crates/(app|convert|core|desktop|render)/|Cargo\.|rust-toolchain|about\.|media-build/|scripts/(mac/|notices\.ps1|licences/|changes)|\.github/workflows/(ci|build-macos|media-unix|release)\.yml)'
# The Linux packages.
has linpack '^(crates/(app|convert|core|desktop|render)/|Cargo\.|rust-toolchain|about\.|media-build/|scripts/(linux/|notices\.ps1|licences/|changes)|LICENSE|\.github/workflows/(ci|build-linux|media-unix|release)\.yml)'
