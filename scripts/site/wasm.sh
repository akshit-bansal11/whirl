#!/usr/bin/env bash
# The website's wheel into site/.wasm/: wheel.wasm, and wheel.png, the same wheel drawn natively.
# Run by CI and by the host's build, before site/build.mjs.
set -euo pipefail
cd "$(dirname "$0")/../.."

# A build host may come without Rust. The version is that of rust-toolchain.toml.
if ! command -v rustup >/dev/null; then
  # A fixed rustup-init, checked before it runs. For x86-64 Linux, which the build hosts are.
  version=1.29.4
  sha256=dd881cd289f588cae10e098b675fe77e2dc66cba7246a2ef2381f33a0f363c13
  init="$(mktemp -d)/rustup-init"
  curl -sSfL --retry 5 --retry-all-errors --retry-delay 3 -o "$init" \
    "https://static.rust-lang.org/rustup/archive/$version/x86_64-unknown-linux-gnu/rustup-init"
  echo "$sha256  $init" | sha256sum -c --strict
  chmod +x "$init"
  "$init" -y --profile minimal --default-toolchain none
  . "$HOME/.cargo/env"
fi
rustup toolchain install
rustup target add wasm32-wasip1

out=site/.wasm
mkdir -p "$out"
# The crate type is named here: with the rlib beside it, cargo would build without LTO.
# simd128: tiny-skia draws with it. Every browser that has WebGL2 has it.
RUSTFLAGS="-C target-feature=+simd128" cargo rustc --locked --profile web --target wasm32-wasip1 -p whirl-web --lib --crate-type cdylib
cp target/wasm32-wasip1/web/whirl_web.wasm "$out/wheel.wasm"
cargo run --locked --release -p whirl-web --example poster -- \
  site/fonts/CascadiaMono.ttf site/fonts/selawk.ttf "$out/wheel.png" "$out/floor"

raw=$(wc -c < "$out/wheel.wasm")
zipped=$(gzip -9 -c "$out/wheel.wasm" | wc -c)
echo "wheel.wasm bytes: $raw, gzip: $zipped"
if [ "$zipped" -gt $((900 * 1024)) ]; then
  echo "::warning::wheel.wasm is over 900 KB gzip: $zipped"
fi
