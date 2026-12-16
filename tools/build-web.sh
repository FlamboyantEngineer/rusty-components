#!/usr/bin/env bash
# Builds every lab for the web into dist/web/ (index.html, rusty_labs.js, rusty_labs_bg.wasm).
# Serve the folder and open index.html?lab=<lab>&theme=light|dark&flavor=reference|shadcn.
# Needs the wasm32-unknown-unknown target and wasm-bindgen-cli at the version Cargo.lock pins.
#
#   tools/build-web.sh            the small build: the `web` profile, no function names
#   tools/build-web.sh --debug    the release profile, keeping function names for panic traces
#   tools/build-web.sh --wasm-opt also runs binaryen's wasm-opt -Oz (smaller file, larger gzip)
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/dist/web"
profile=web
strip=(--remove-name-section --remove-producers-section)
opt=false
for arg in "$@"; do
  case "$arg" in
    --debug) profile=release; strip=() ;;
    --wasm-opt) opt=true ;;
    *) echo "unknown option: $arg" >&2; exit 2 ;;
  esac
done
if $opt && ! command -v wasm-opt >/dev/null; then
  echo "--wasm-opt needs binaryen's wasm-opt on PATH (npm i -g binaryen)" >&2
  exit 1
fi
# The lab library is a plain rlib; only the web build asks for a cdylib.
cargo rustc --manifest-path "$root/Cargo.toml" -p rusty-labs --lib --profile "$profile" \
  --target wasm32-unknown-unknown --crate-type cdylib
mkdir -p "$out"
wasm-bindgen --target web --no-typescript --out-dir "$out" --out-name rusty_labs "${strip[@]}" \
  "$root/target/wasm32-unknown-unknown/$profile/rusty_labs.wasm"
cp "$root/labs/web/index.html" "$out/index.html"
if $opt; then
  wasm-opt -Oz --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext \
    --enable-mutable-globals --enable-reference-types --enable-multivalue \
    "$out/rusty_labs_bg.wasm" -o "$out/rusty_labs_bg.wasm"
fi
du -h "$out"/*
