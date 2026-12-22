#!/usr/bin/env bash
# Builds the Docs, Sheets, Slides and Canvas engines from packages/ into ../misty-ui.
# Docs' PDF importer (docs/pkg-pdf) is prebuilt: its source isn't in this repo.
set -euo pipefail
command -v wasm-opt >/dev/null || { echo "Install binaryen first: it provides wasm-opt." >&2; exit 1; }
packages="$(cd "$(dirname "$0")/../packages" && pwd)"
ui="$(cd "$packages/../../misty-ui" && pwd)"
export CARGO_PROFILE_RELEASE_LTO=true CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_PANIC=abort CARGO_PROFILE_RELEASE_STRIP=debuginfo

# build <workspace> <crate> <optimisation level>: leaves the path of the result in $built.
build() {
  local target="${CARGO_TARGET_DIR:-$packages/$1/target}"
  (cd "$packages/$1" && CARGO_TARGET_DIR="$target" CARGO_PROFILE_RELEASE_OPT_LEVEL="$3" \
    cargo build --locked --release -p "$2" --lib --target wasm32-unknown-unknown)
  built="$target/wasm32-unknown-unknown/release/${2//-/_}.wasm"
}

shrink() {
  wasm-opt "$1" --strip-debug --enable-bulk-memory --enable-nontrapping-float-to-int \
    --enable-sign-ext --enable-mutable-globals --enable-reference-types --enable-multivalue "$2" -o "$2"
}

for app in docs sheets slides; do
  version="$(grep -A1 'name = "wasm-bindgen"$' "$packages/$app/Cargo.lock" | sed -n 's/version = "\(.*\)"/\1/p')"
  bindgen="$(command -v wasm-bindgen || true)"
  if [[ -z "$bindgen" || "$("$bindgen" --version)" != "wasm-bindgen $version" ]]; then
    root="${TMPDIR:-/tmp}/wasm-bindgen-$version"
    bindgen="$root/bin/wasm-bindgen"
    [[ -x "$bindgen" ]] || cargo install wasm-bindgen-cli --version "$version" --locked --root "$root"
  fi
  build "$app" "misty-$app-wasm" z
  "$bindgen" --target web --out-dir "$ui/$app/pkg" "$built"
  shrink -Oz "$ui/$app/pkg/misty_${app}_wasm_bg.wasm"
done

build canvas/crates misty-canvas-sheet z
cp "$built" "$ui/canvas/sheet/engine/misty_canvas_sheet.wasm"
shrink -Oz "$ui/canvas/sheet/engine/misty_canvas_sheet.wasm"
build canvas/crates misty-canvas-formula s
cp "$built" "$ui/canvas/database/formula/misty_canvas_formula.wasm"
shrink -Os "$ui/canvas/database/formula/misty_canvas_formula.wasm"
