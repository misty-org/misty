#!/usr/bin/env bash
set -euo pipefail

# Bundles Misty's macOS `.app` with proprietary-codec Chromium Embedded Framework.framework
# and CEF Helper `.app` bundles (with Hardened Runtime helper entitlements when signed).
#
# Usage:
#   CEF_PATH="$HOME/.local/share/cef" ./scripts/bundle_cef_macos.sh [debug|release]

PROFILE="${1:-debug}"
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CEF_DIR="${CEF_PATH:-$HOME/.local/share/cef}"
TAURI_DIR="$ROOT_DIR/desktop/src-tauri"
ENTITLEMENTS="$TAURI_DIR/../../packaging/desktop/Entitlements.plist"
HELPER_ENTITLEMENTS="$TAURI_DIR/../../packaging/desktop/Entitlements.helper.plist"

# Ensure the SHA-256-pinned proprietary-codec CEF build is present and up to date.
CEF_PATH="$CEF_DIR" node "$ROOT_DIR/scripts/cefFetch.ts"

CARGO_FLAGS=()
if [[ "$PROFILE" == "release" ]]; then
  CARGO_FLAGS+=(--release)
fi

echo "Building misty-cef-helper (profile=$PROFILE)..."
CEF_PATH="$CEF_DIR" cargo +1.96.0 build \
  --manifest-path "$TAURI_DIR/Cargo.toml" \
  -p misty-cef --bin misty-cef-helper "${CARGO_FLAGS[@]}"

echo "Bundling Misty macOS app with CEF from $CEF_DIR (profile=$PROFILE)..."
OUT_DIR="$TAURI_DIR/target/cef-bundle"
CEF_PATH="$CEF_DIR" cargo +1.96.0 run \
  --manifest-path "$TAURI_DIR/Cargo.toml" \
  -p cef --bin bundle-cef-app -- \
  misty-desktop -o "$OUT_DIR"

if [[ -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then
  APP_BUNDLE="$OUT_DIR/misty-desktop.app"
  if [[ -d "$APP_BUNDLE" ]]; then
    echo "Signing CEF helper bundles and app with hardened runtime entitlements..."
    for helper in "$APP_BUNDLE"/Contents/Frameworks/*" Helper"*.app; do
      [[ -d "$helper" ]] || continue
      codesign --force --options runtime --sign "$APPLE_SIGNING_IDENTITY" \
        --entitlements "$HELPER_ENTITLEMENTS" "$helper"
    done
    codesign --force --options runtime --sign "$APPLE_SIGNING_IDENTITY" \
      --entitlements "$ENTITLEMENTS" "$APP_BUNDLE"
  fi
fi

echo "Done: $OUT_DIR"
