#!/usr/bin/env bash
# The website's wheel into site/.wasm/: wheel.wasm, and wheel.png, the same wheel drawn natively.
# Run by CI and by the host's build, before site/build.mjs.
set -euo pipefail
cd "$(dirname "$0")/../.."

# A build host may come without Rust. The version is that of rust-toolchain.toml.
if ! command -v rustup >/dev/null; then
  curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none
  . "$HOME/.cargo/env"
fi
rustup toolchain install
rustup target add wasm32-wasip1

out=site/.wasm
mkdir -p "$out"
# The crate type is named here: with the rlib beside it, cargo would build without LTO.
cargo rustc --locked --profile web --target wasm32-wasip1 -p whirl-web --lib --crate-type cdylib
cp target/wasm32-wasip1/web/whirl_web.wasm "$out/wheel.wasm"
cargo run --locked --release -p whirl-web --example poster -- \
  site/fonts/CascadiaMono.ttf site/fonts/selawk.ttf "$out/wheel.png"

raw=$(wc -c < "$out/wheel.wasm")
zipped=$(gzip -9 -c "$out/wheel.wasm" | wc -c)
echo "wheel.wasm bytes: $raw, gzip: $zipped"
if [ "$zipped" -gt $((900 * 1024)) ]; then
  echo "::warning::wheel.wasm is over 900 KB gzip: $zipped"
fi
