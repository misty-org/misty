#!/usr/bin/env bash
# Builds the Docs, Sheets, Slides and page engines from misty-office into ../misty-ui/desktop. Each is the
# same crate with only its own part turned on, so a page loads no more than it needs.
set -euo pipefail
command -v wasm-opt >/dev/null || { echo "Install binaryen first: it provides wasm-opt." >&2; exit 1; }
office="$(cd "$(dirname "$0")/../desktop/src-tauri/crates/misty-office" && pwd)"
ui="$(cd "$(dirname "$0")/../../misty-ui/desktop" && pwd)"
target="${CARGO_TARGET_DIR:-$office/target}"
built="$target/wasm32-unknown-unknown/release/misty_office.wasm"
export CARGO_PROFILE_RELEASE_LTO=true CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_PANIC=abort CARGO_PROFILE_RELEASE_STRIP=debuginfo

# build <feature> <optimisation level>: leaves the result in $built, until the next one.
build() {
  (cd "$office" && CARGO_TARGET_DIR="$target" CARGO_PROFILE_RELEASE_OPT_LEVEL="$2" \
    cargo rustc --locked --release --lib --crate-type cdylib --target wasm32-unknown-unknown \
    --no-default-features --features "$1")
}

shrink() {
  wasm-opt "$1" --strip-debug --enable-bulk-memory --enable-nontrapping-float-to-int \
    --enable-sign-ext --enable-mutable-globals --enable-reference-types --enable-multivalue "$2" -o "$2"
}

version="$(grep -A1 'name = "wasm-bindgen"$' "$office/Cargo.lock" | sed -n 's/version = "\(.*\)"/\1/p')"
bindgen="$(command -v wasm-bindgen || true)"
if [[ -z "$bindgen" || "$("$bindgen" --version)" != "wasm-bindgen $version" ]]; then
  root="${TMPDIR:-/tmp}/wasm-bindgen-$version"
  bindgen="$root/bin/wasm-bindgen"
  [[ -x "$bindgen" ]] || cargo install wasm-bindgen-cli --version "$version" --locked --root "$root"
fi

for app in docs sheets slides; do
  build "$app-web" z
  "$bindgen" --target web --out-name "misty_${app}_wasm" --out-dir "$ui/$app/pkg" "$built"
  shrink -Oz "$ui/$app/pkg/misty_${app}_wasm_bg.wasm"
done

build notes-formula s
cp "$built" "$ui/page/database/formula/misty_canvas_formula.wasm"
shrink -Os "$ui/page/database/formula/misty_canvas_formula.wasm"
