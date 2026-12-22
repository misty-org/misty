#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../packages/canvas/crates"
export CARGO_PROFILE_RELEASE_LTO=true CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_PANIC=abort CARGO_PROFILE_RELEASE_STRIP=true
CARGO_PROFILE_RELEASE_OPT_LEVEL=z cargo build -q --release -p misty-canvas-sheet --lib --target wasm32-unknown-unknown
CARGO_PROFILE_RELEASE_OPT_LEVEL=s cargo build -q --release -p misty-canvas-formula --lib --target wasm32-unknown-unknown
target="${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release"
cp "$target/misty_canvas_sheet.wasm" ../sheet/engine/misty_canvas_sheet.wasm
cp "$target/misty_canvas_formula.wasm" ../database/formula/misty_canvas_formula.wasm
if command -v wasm-opt >/dev/null; then
  wasm-opt -Oz --strip-debug --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals ../sheet/engine/misty_canvas_sheet.wasm -o ../sheet/engine/misty_canvas_sheet.wasm
  wasm-opt -Os --strip-debug --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals ../database/formula/misty_canvas_formula.wasm -o ../database/formula/misty_canvas_formula.wasm
fi
