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
# The Python entry point owns cleanup, compilation and both packaging tools.
if [[ $OSTYPE == msys* ]] && command -v py >/dev/null; then
  exec py -3 "$root/tools/clean-build.py" web "$@"
fi
exec python3 "$root/tools/clean-build.py" web "$@"
