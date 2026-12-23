#!/usr/bin/env bash
# Collects the licences that ship with azdocs into a folder.
#
#   ./scripts/notices.sh FOLDER
#
# dependency-licenses.html comes from cargo-about and is added when it has
# been generated (see docs/development/releases.md).
set -euo pipefail
cd "$(dirname "$0")/.."

out="${1:?usage: notices.sh FOLDER}"
mkdir -p "$out/fonts"
cp LICENSE THIRD_PARTY_NOTICES.md docs/licenses/Microsoft-MIT.txt docs/licenses/typst-assets-NOTICE.txt "$out/"
cp data/fonts/OFL.txt "$out/fonts/IBM-Plex-OFL.txt"
cp desktop/gpui/assets/Inter-OFL.txt "$out/fonts/"
if [[ -f output/licenses/dependency-licenses.html ]]; then
    cp output/licenses/dependency-licenses.html "$out/"
fi
