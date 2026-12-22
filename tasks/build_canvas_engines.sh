#!/usr/bin/env bash
set -euo pipefail
ui="$(cd "$(dirname "$0")/../../misty-ui/canvas" && pwd)"
cd "$(dirname "$0")/../packages/canvas/crates"
export CARGO_PROFILE_RELEASE_LTO=true CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_PANIC=abort CARGO_PROFILE_RELEASE_STRIP=true
CARGO_PROFILE_RELEASE_OPT_LEVEL=z cargo build -q --release -p misty-canvas-sheet --lib --target wasm32-unknown-unknown
CARGO_PROFILE_RELEASE_OPT_LEVEL=s cargo build -q --release -p misty-canvas-formula --lib --target wasm32-unknown-unknown
target="${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release"
cp "$target/misty_canvas_sheet.wasm" "$ui/sheet/engine/misty_canvas_sheet.wasm"
cp "$target/misty_canvas_formula.wasm" "$ui/database/formula/misty_canvas_formula.wasm"
if command -v wasm-opt >/dev/null; then
  wasm-opt -Oz --strip-debug --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals "$ui/sheet/engine/misty_canvas_sheet.wasm" -o "$ui/sheet/engine/misty_canvas_sheet.wasm"
  wasm-opt -Os --strip-debug --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals "$ui/database/formula/misty_canvas_formula.wasm" -o "$ui/database/formula/misty_canvas_formula.wasm"
fi
