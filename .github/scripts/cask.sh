#!/bin/sh
# Prints the Homebrew cask for a release.
#
# Usage: cask.sh <version> <folder with the release's .sha256 files>

set -eu

version="$1"
sums="$2"

sum() {
    value="$(cut -d' ' -f1 "$sums/$1.sha256")"
    case "$value" in
        *[!0-9a-f]*|"") echo "cask: $1.sha256 does not hold a checksum" >&2; exit 1 ;;
    esac
    [ "${#value}" -eq 64 ] || { echo "cask: $1.sha256 does not hold a checksum" >&2; exit 1; }
    echo "$value"
}

app="$(sum azdocs-desktop-macos-arm64.dmg)"
intel="$(sum azdocs-darwin-amd64.tar.gz)"
linux_intel="$(sum azdocs-linux-amd64.tar.gz)"
linux_arm="$(sum azdocs-linux-arm64.tar.gz)"
releases="https://github.com/russmckendrick/azdocs/releases/download/v#{version}"

cat <<EOF
cask "azdocs" do
  version "$version"

  on_macos do
    on_arm do
      sha256 "$app"

      url "$releases/azdocs-desktop-macos-arm64.dmg"

      depends_on macos: :ventura

      app "azdocs.app"
      binary "#{appdir}/azdocs.app/Contents/MacOS/azdocs"
      manpage "#{appdir}/azdocs.app/Contents/Resources/azdocs.1"
      bash_completion "#{appdir}/azdocs.app/Contents/Resources/completions/azdocs.bash"
      fish_completion "#{appdir}/azdocs.app/Contents/Resources/completions/azdocs.fish"
      zsh_completion "#{appdir}/azdocs.app/Contents/Resources/completions/_azdocs"
    end
    on_intel do
      sha256 "$intel"

      url "$releases/azdocs-darwin-amd64.tar.gz"

      binary "azdocs"
    end
  end

  on_linux do
    on_arm do
      sha256 "$linux_arm"

      url "$releases/azdocs-linux-arm64.tar.gz"

      binary "azdocs"
    end
    on_intel do
      sha256 "$linux_intel"

      url "$releases/azdocs-linux-amd64.tar.gz"

      binary "azdocs"
    end
  end

  name "azdocs"
  desc "Audit, explore and document Azure estates from local snapshots"
  homepage "https://github.com/russmckendrick/azdocs"

  livecheck do
    url :url
    strategy :github_latest
  end
end
EOF
