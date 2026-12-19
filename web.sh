#!/bin/sh
# Build the game for the browser (WebAssembly) and serve it locally.
# Usage: ./web.sh          build + serve on http://localhost:8080
#        ./web.sh --build  build only
set -e
cd "$(dirname "$0")"

RUSTFLAGS="-C link-arg=--allow-undefined" cargo build --release --target wasm32-unknown-unknown
mkdir -p web
cp target/wasm32-unknown-unknown/release/aoe.wasm web/
if [ ! -f web/mq_js_bundle.js ]; then
    cp "$HOME/.cargo/registry/src"/*/macroquad-0.4.16/js/mq_js_bundle.js web/
fi

if [ "$1" = "--build" ]; then
    echo "built web/aoe.wasm"
    exit 0
fi

echo "serving at http://localhost:8080"
exec python3 -m http.server 8080 --directory web
