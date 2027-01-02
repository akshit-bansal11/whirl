#!/usr/bin/env bash
# Which parts of CI a change needs, as name=true|false lines. Usage: changes.sh <base commit>
# WORKFLOW is the running workflow's name: any but CI (a release calls ci.yml as its gate) turns
# every part on, as do dev, main and a file no pattern knows.
set -euo pipefail

# Plain names for non-ASCII files, and both names of a moved one.
if ! files=$(git -c core.quotePath=off diff --no-renames --name-only "${1:-}" HEAD 2>/dev/null); then
  files=$(git -c core.quotePath=off ls-files)
fi

# Every part runs on dev and main, and for a file that nothing below knows.
known='^(crates/(app|convert|core|desktop|render|shell-test|web)/|src-tauri/|media-build/|installer/|e2e/|site/|assets/brand/|docs/|scripts/|\.cargo/|\.github/|Cargo\.|deny\.toml|rust-toolchain|about\.(toml|hbs)$|vercel\.json$|LICENSE|[^/]*\.md$)'
all=false
case " ${GITHUB_HEAD_REF:-} ${GITHUB_REF_NAME:-} " in *' dev '* | *' main '*) all=true ;; esac
if [ "${WORKFLOW:-CI}" != CI ] || grep -qvE "$known|^$" <<<"$files"; then
  all=true
fi

# has <name> <pattern> [pattern of files that do not count]
has() {
  local counted=$files
  [ -z "${3:-}" ] || counted=$(grep -vE "$3" <<<"$files" || true)
  if [ "$all" = true ] || grep -qE "$2" <<<"$counted"; then
    echo "$1=true"
  else
    echo "$1=false"
  fi
}

# What the Windows, Linux and macOS programs share. The Windows ones never use crates/desktop.
shared='^(crates/(app|convert|core|render|shell-test)/|Cargo\.|deny\.toml|rust-toolchain|scripts/changes|\.github/workflows/ci\.yml)'
# What only one of the other two systems uses.
linux_only='^(crates/desktop/src/linux/|crates/desktop/ci/(x11|wayland|others\.py|source\.py|target\.py|watcher\.py)|crates/desktop/examples/vpointer)'
mac_only='^(crates/desktop/src/mac/|crates/desktop/ci/drive\.sh|crates/desktop/examples/poke)'

has core "$shared"
# The Linux app and the macOS app: each is run for the shared files and its own.
has linux "$shared|^crates/desktop/" "$mac_only"
has mac "$shared|^crates/desktop/" "$linux_only"
has audit '(^|/)Cargo\.(toml|lock)$|^deny\.toml$'
has shell '^(src-tauri/|crates/|installer/|e2e/(shell-drive|tap|drag)|\.cargo/|Cargo\.|rust-toolchain|\.github/workflows/ci\.yml)' '^crates/desktop/'
has convert '^(crates/convert/|media-build/|crates/app/src/icons\.rs|crates/render/src/itemize\.rs|Cargo\.|rust-toolchain|\.github/workflows/(ci|media|media-unix)\.yml)'
# The converter and its media tools on an Intel Mac.
has intel '^(crates/convert/|media-build/|\.github/workflows/media-unix\.yml)'
has upscale '^(crates/core/src/(addons|upscale)\.rs|crates/convert/src/(addon|picture/upscale)|e2e/upscale)'
# The site shows the app's own wheel, built from these crates.
has site '^(site/|vercel\.json$|assets/brand/|scripts/site/|crates/(app|core|render|web)/|\.github/workflows/(ci|site|site-deploy)\.yml)'
has smoke '^(src-tauri/|crates/(app|convert|core|render|shell-test)/|installer/|e2e/|\.cargo/|Cargo\.|rust-toolchain|\.github/workflows/(ci|smoke)\.yml)'
# The installer: ci.yml builds it for these.
has build '^(installer/|about\.toml|about\.hbs|scripts/notices\.ps1|scripts/licences/|\.github/workflows/(build|release)\.yml)'
# The macOS and Linux packages: for their packaging files, macOS also for the drive it runs.
package='about\.|media-build/|scripts/(notices\.ps1|licences/)|\.github/workflows/(media-unix|release)\.yml'
has macpack "^($package|scripts/mac/|crates/desktop/ci/(drive|settings)\.sh|\.github/workflows/build-macos\.yml)"
has linpack "^($package|scripts/linux/|\.github/workflows/build-linux\.yml)"
