#!/usr/bin/env bash
# Bundles the workflow engine from packages/workflows for the Rust crate that runs it.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root/packages/workflows"
for entry in engine code; do
  "$root/node_modules/.bin/esbuild" "src/runtime/${entry}_entry.ts" --bundle --minify --format=iife \
    --target=es2023 --outfile="$root/desktop/src-tauri/crates/misty-agents/src/workflows/js/$entry.js"
done
