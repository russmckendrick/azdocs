#!/usr/bin/env bash
# Builds azdocs.app: the desktop app, the command and the MCP server in one.
#
#   ./scripts/bundle-macos.sh [release|debug]
#
# Environment:
#   FEATURES       Cargo features to add to `app`, such as dev-stats.
#   SIGN_IDENTITY  A "Developer ID Application: Name (TEAMID)" identity.
#                  Without one the app runs on this Mac but not on others.
set -euo pipefail
cd "$(dirname "$0")/.."

profile="${1:-release}"
identity="${SIGN_IDENTITY:--}"
flags=(-p azdocs-cli --features "app${FEATURES:+,$FEATURES}" --locked)
[[ "$profile" == "release" ]] && flags+=(--release)
cargo build "${flags[@]}"

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
app="target/bundle/azdocs.app"
resources="$app/Contents/Resources"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$resources/completions"
cp "target/$profile/azdocs" "$app/Contents/MacOS/azdocs"
cp packaging/macos/AppIcon.icns "$resources/"
sed "s/__VERSION__/$version/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
./scripts/notices.sh "$resources/notices"

# Homebrew links these for the command. The program outside the bundle writes
# them: macOS refuses output from an unsigned app into itself.
program="target/$profile/azdocs"
"$program" man > "$resources/azdocs.1"
"$program" completions bash > "$resources/completions/azdocs.bash"
"$program" completions fish > "$resources/completions/azdocs.fish"
"$program" completions zsh > "$resources/completions/_azdocs"

# Notarising needs the hardened runtime and a timestamp. The hardened runtime
# is on for local builds too, so that anything it stops is found early.
stamp=(--timestamp)
[[ "$identity" == "-" ]] && stamp=()
codesign --force --options runtime ${stamp[@]+"${stamp[@]}"} --sign "$identity" "$app"
echo "Built $app"
