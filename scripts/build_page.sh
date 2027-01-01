#!/usr/bin/env bash
# Bundles the script that reads agents' pages from desktop/src-tauri/page-script for the app that runs it.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root/desktop/src-tauri"
"$root/node_modules/.bin/esbuild" page-script/index.ts --bundle --minify-syntax --format=iife \
  --target=es2023 --legal-comments=none --outfile=src/browser/agent_pages/page_agent/page_script.js
