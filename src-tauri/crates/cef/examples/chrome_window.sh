#!/bin/sh
# Builds the Chrome window proof as an app of its own and opens it. Pass --check to measure it.
set -eu
crate=$(cd "$(dirname "$0")/.." && pwd)
tauri=$(cd "$crate/../.." && pwd)
export CEF_PATH="${CEF_PATH:-$HOME/.local/share/cef}"
cargo build --locked --manifest-path "$tauri/Cargo.toml" -p misty-cef --bin misty-cef-helper --example chrome_window
built="$tauri/target/debug"
name=chrome-window-test
contents="$tauri/target/tmp/Chrome Window Test.app/Contents"
mkdir -p "$contents/MacOS" "$contents/Frameworks"
plist() {
  cat > "$1" <<XML
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>$2</string>
<key>CFBundleName</key><string>$2</string>
<key>CFBundleIdentifier</key><string>$3</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>1</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSMicrophoneUsageDescription</key><string>Only for the microphone question in this test.</string>
$4
</dict></plist>
XML
}
plist "$contents/Info.plist" "$name" com.mistysys.desktop.chrome-window-test ""
# A signed program is replaced, never written over: macOS refuses to run one that changed in place.
replace() {
  cp "$1" "$2.new"
  mv -f "$2.new" "$2"
}
replace "$built/examples/chrome_window" "$contents/MacOS/$name"
framework="Chromium Embedded Framework.framework"
[ -e "$contents/Frameworks/$framework" ] || cp -cR "$CEF_PATH/$framework" "$contents/Frameworks/"
for kind in "" " (GPU)" " (Renderer)" " (Plugin)" " (Alerts)"; do
  helper="$name Helper$kind"
  mkdir -p "$contents/Frameworks/$helper.app/Contents/MacOS"
  replace "$built/misty-cef-helper" "$contents/Frameworks/$helper.app/Contents/MacOS/$helper"
  plist "$contents/Frameworks/$helper.app/Contents/Info.plist" "$helper" com.mistysys.desktop.chrome-window-test.helper "<key>LSUIElement</key><true/>"
done
# `open` makes it the active app, so the keyboard works as it would for a person.
output="$tauri/target/tmp/chrome-window-test.txt"
: > "$output"
open -n -W ${NO_TOOLBAR:+--env "NO_TOOLBAR=1"} --env "SHOTS=${SHOTS:-}" --env "EXTENSION=$crate/examples/chrome_window_extension" --stdout "$output" --stderr "$output" "$tauri/target/tmp/Chrome Window Test.app" --args "$@"
cat "$output"
