#!/bin/sh
# Tries the parts of the module that don't need a phone, on this Mac: once on its own disk, where copies share
# their contents, and once on a small drive that can't do that and fills up. Everything it makes is thrown away.
set -e
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'hdiutil detach -quiet "$work/drive" 2>/dev/null || true; rm -rf "$work"' EXIT
swiftc -swift-version 5 -suppress-warnings "$here"/../ios/OpenFolder.swift "$here"/../ios/KeptFolders.swift "$here"/main.swift -o "$work/trial"
hdiutil create -quiet -size 200m -fs ExFAT -volname MistyTrial "$work/drive.dmg"
hdiutil attach -quiet -nobrowse -mountpoint "$work/drive" "$work/drive.dmg"
"$work/trial" "$work/drive"
