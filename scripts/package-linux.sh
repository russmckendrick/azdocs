#!/usr/bin/env bash
# Packs a built azdocs, with the desktop app in it, as a .deb and a .tar.gz.
#
#   ./scripts/package-linux.sh PROGRAM NAME
#
# Writes NAME.deb and NAME.tar.gz. Needs dpkg-dev.
set -euo pipefail
cd "$(dirname "$0")/.."

program="${1:?usage: package-linux.sh PROGRAM NAME}"
name="${2:?usage: package-linux.sh PROGRAM NAME}"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
id=dev.azdocs.desktop
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

root="$work/azdocs"
install -Dm755 "$program" "$root/usr/bin/azdocs"
install -Dm644 "packaging/linux/$id.desktop" "$root/usr/share/applications/$id.desktop"
install -Dm644 packaging/linux/icon.png "$root/usr/share/icons/hicolor/512x512/apps/$id.png"
mkdir -p "$root/usr/share/man/man1" "$root/usr/share/bash-completion/completions" \
    "$root/usr/share/fish/vendor_completions.d" "$root/usr/share/zsh/vendor-completions"
"$program" man | gzip -9n > "$root/usr/share/man/man1/azdocs.1.gz"
"$program" completions bash > "$root/usr/share/bash-completion/completions/azdocs"
"$program" completions fish > "$root/usr/share/fish/vendor_completions.d/azdocs.fish"
"$program" completions zsh > "$root/usr/share/zsh/vendor-completions/_azdocs"
./scripts/notices.sh "$root/usr/share/doc/azdocs"
mv "$root/usr/share/doc/azdocs/LICENSE" "$root/usr/share/doc/azdocs/copyright"

# The archive has the same folders, to copy into ~/.local or /usr/local.
tar -czf "$name.tar.gz" -C "$root/usr" .

# Ask which packages the libraries it links to come from.
mkdir -p "$work/debian"
touch "$work/debian/control"
needs="$(cd "$work" && dpkg-shlibdeps -O azdocs/usr/bin/azdocs | sed -n 's/^shlibs:Depends=//p')"
mkdir "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<CONTROL
Package: azdocs
Version: $version
Architecture: $(dpkg --print-architecture)
Maintainer: Russ McKendrick <russmckendrick@users.noreply.github.com>
Section: utils
Priority: optional
Homepage: https://github.com/russmckendrick/azdocs
Depends: $needs, libvulkan1
Recommends: mesa-vulkan-drivers
Description: Audit, explore and document Azure estates
 Collects an Azure estate into a local snapshot with a read-only account, then
 explores it, compares it over time and writes reports and diagrams offline.
 Works as a desktop app, a command and an MCP server for AI assistants.
CONTROL
dpkg-deb --build --root-owner-group "$root" "$name.deb"
