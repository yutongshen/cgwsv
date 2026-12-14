#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
cargo build -p cgwsv
cargo build -p client --target wasm32-unknown-unknown
mkdir -p dist/game/pkg
staging=$(mktemp -d dist/game/pkg/build-XXXXXXXX)
wasm-bindgen --target web --out-dir "$staging" "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/debug/client.wasm"
version=$(cd "$staging" && find . -type f -print0 | sort -z | xargs -0 sha256sum | sha256sum | cut -d' ' -f1)
if [[ -d "dist/game/pkg/$version" ]]; then
    # The same complete package is already published.
    (cd "$staging" && find . -mindepth 1 -depth -delete)
    rmdir "$staging"
else
    mv "$staging" "dist/game/pkg/$version"
fi
cargo run --quiet -p asset-tool -- "${CROSSGATE_BIN:-H:/CrossGate/bin}" dist/game/audio
cp -R assets/art dist/game/
cp src/web/game.css dist/game/
sed "s|./pkg/client.js|./pkg/$version/client.js|" src/web/index.html | sed '/id="audio-catalog"/r dist/game/audio/index.json' > dist/game/index.next.html
mv dist/game/index.next.html dist/game/index.html
