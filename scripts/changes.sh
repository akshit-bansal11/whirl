#!/usr/bin/env bash
# Which parts of CI a change needs, as name=true|false lines. Usage: changes.sh <base commit>
# WORKFLOW is the running workflow's name: any but CI (a release calls ci.yml as its gate) turns
# every part on.
set -euo pipefail

# Plain names for non-ASCII files, and both names of a moved one.
if ! files=$(git -c core.quotePath=off diff --no-renames --name-only "${1:-}" HEAD 2>/dev/null); then
  files=$(git -c core.quotePath=off ls-files)
fi

has() {
  if [ "${WORKFLOW:-CI}" != CI ] || grep -qE "$2" <<<"$files"; then
    echo "$1=true"
  else
    echo "$1=false"
  fi
}

has core '^(crates/|Cargo\.|deny\.toml|rust-toolchain|scripts/changes|\.github/workflows/ci\.yml)'
has shell '^(src-tauri/|crates/|installer/|e2e/(shell-drive|tap|drag)|\.cargo/|Cargo\.|rust-toolchain|\.github/workflows/ci\.yml)'
has convert '^(crates/convert/|media-build/|crates/app/src/icons\.rs|Cargo\.|rust-toolchain|\.github/workflows/(ci|media|media-unix)\.yml)'
has upscale '^(crates/core/src/(addons|upscale)\.rs|crates/convert/src/(addon|picture/upscale)|e2e/upscale|\.github/workflows/ci\.yml)'
has site '^(site/|assets/brand/|\.github/workflows/(ci|site|site-deploy)\.yml)'
has smoke '^(src-tauri/|crates/|installer/|e2e/|\.cargo/|Cargo\.|rust-toolchain|\.github/workflows/(ci|smoke)\.yml)'
# The installer: ci.yml builds it for these.
has build '^(installer/|about\.toml|about\.hbs|scripts/notices\.ps1|scripts/licences/|\.github/workflows/(build|release)\.yml)'
# The macOS package.
has macpack '^(crates/(app|convert|core|desktop|render)/|Cargo\.|rust-toolchain|about\.|media-build/|scripts/(mac/|notices\.ps1|licences/|changes)|\.github/workflows/(ci|build-macos|media-unix|release)\.yml)'
