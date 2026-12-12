#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../packages/canvas/crates"
export CARGO_PROFILE_RELEASE_LTO=true CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_PANIC=abort CARGO_PROFILE_RELEASE_STRIP=true
CARGO_PROFILE_RELEASE_OPT_LEVEL=z cargo build -q --release -p oc-sheet --lib --target wasm32-unknown-unknown
CARGO_PROFILE_RELEASE_OPT_LEVEL=s cargo build -q --release -p oc-formula --lib --target wasm32-unknown-unknown
target="${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release"
cp "$target/oc_sheet.wasm" ../sheet/engine/oc_sheet.wasm
cp "$target/oc_formula.wasm" ../database/formula/oc_formula.wasm
if command -v wasm-opt >/dev/null; then
  wasm-opt -Oz --strip-debug ../sheet/engine/oc_sheet.wasm -o ../sheet/engine/oc_sheet.wasm
  wasm-opt -Os --strip-debug ../database/formula/oc_formula.wasm -o ../database/formula/oc_formula.wasm
fi
