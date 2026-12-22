#!/bin/sh
set -eu

workspace_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$workspace_root"

CARGO_PROFILE_RELEASE_STRIP=none cargo build -p exoalign-app --lib --target wasm32-unknown-unknown --release
wasm-bindgen \
  --target web \
  --out-dir app/web/pkg \
  --out-name exoalign_app \
  target/wasm32-unknown-unknown/release/exoalign_app.wasm
