#!/bin/sh
# Build a local development bundle for side-by-side testing in Finder.
set -eu
cd "$(dirname "$0")"
cargo build --locked --features dev-stats
cargo build --manifest-path ../../Cargo.toml --locked -p azdocs-desktop --example gpui_capture
app="target/debug/azdocs GPUI.app/Contents"
mkdir -p "$app/MacOS" "$app/Resources"
cp ../../target/debug/examples/gpui_capture "$app/MacOS/gpui_capture.new"
mv -f "$app/MacOS/gpui_capture.new" "$app/MacOS/gpui_capture"
cp target/debug/azdocs-gpui "$app/MacOS/azdocs-gpui.new"
mv -f "$app/MacOS/azdocs-gpui.new" "$app/MacOS/azdocs-gpui"
cp ../src-tauri/icons/icon.icns "$app/Resources/icon.icns"
cat > "$app/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>com.azdocs.gpui</string>
  <key>CFBundleExecutable</key><string>azdocs-gpui</string>
  <key>CFBundleName</key><string>azdocs GPUI</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
