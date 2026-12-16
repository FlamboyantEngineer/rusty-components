#!/usr/bin/env bash
# Builds every lab for the web into dist/web/ (index.html, rusty_labs.js, rusty_labs_bg.wasm).
# Serve the folder and open index.html?lab=<lab>&theme=light|dark&flavor=reference|shadcn.
# Needs the wasm32-unknown-unknown target and wasm-bindgen-cli at the version Cargo.lock pins.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/dist/web"
# The lab library is a plain rlib; only the web build asks for a cdylib.
cargo rustc --manifest-path "$root/Cargo.toml" -p rusty-labs --lib --release \
  --target wasm32-unknown-unknown --crate-type cdylib
mkdir -p "$out"
wasm-bindgen --target web --no-typescript --out-dir "$out" \
  "$root/target/wasm32-unknown-unknown/release/rusty_labs.wasm"
cp "$root/labs/web/index.html" "$out/index.html"
if command -v wasm-opt >/dev/null; then
  wasm-opt -Oz "$out/rusty_labs_bg.wasm" -o "$out/rusty_labs_bg.wasm"
fi
du -h "$out"/*
