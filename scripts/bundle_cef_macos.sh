#!/usr/bin/env bash
set -euo pipefail

# Bundles Misty's macOS `.app` with Chromium Embedded Framework.framework
# and CEF Helper `.app` bundles using `cef`'s `bundle-cef-app`.
#
# Usage:
#   CEF_PATH="$HOME/.local/share/cef" ./scripts/bundle_cef_macos.sh [debug|release]

PROFILE="${1:-debug}"
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CEF_DIR="${CEF_PATH:-$HOME/.local/share/cef}"

if [[ ! -d "$CEF_DIR" ]]; then
  echo "CEF directory not found at $CEF_DIR. Run a cargo build of misty-cef first or set CEF_PATH." >&2
  exit 1
fi

echo "Bundling Misty macOS app with CEF from $CEF_DIR (profile=$PROFILE)..."
CEF_PATH="$CEF_DIR" cargo +1.96.0 run \
  --manifest-path "$ROOT_DIR/desktop/src-tauri/Cargo.toml" \
  -p cef --bin bundle-cef-app -- \
  misty-desktop -o "$ROOT_DIR/desktop/src-tauri/target/cef-bundle"
echo "Done: $ROOT_DIR/desktop/src-tauri/target/cef-bundle"
