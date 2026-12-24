# Installation

One program is the desktop app, the `azdocs` command and the
[MCP server for AI assistants](mcp.md). Some packages leave the window out:

| Platform | Desktop app and command | Command alone |
|---|---|---|
| macOS Apple silicon | Homebrew or DMG | Archive |
| macOS Intel | – | Homebrew or archive |
| Windows x86-64 | MSI | Archive |
| Linux x86-64 and ARM64 | DEB or archive | Homebrew or archive |

**Most people:** on a Mac or Linux use [Homebrew](#homebrew); on Windows download
the MSI from [GitHub Releases](#github-releases). Then check it:

```sh
azdocs --version
azdocs check --help
```

## Homebrew

```sh
brew install --cask russmckendrick/tap/azdocs
azdocs --version
```

On an Apple silicon Mac this installs the signed and notarized app and links the
command inside it, with its manual page and shell completions. On Intel Macs and
Linux it installs the command alone. `brew upgrade --cask azdocs` updates it. A Mac app
installed from the disk image can [update itself](desktop.md#about-and-updates).

### Moving from 0.4 or earlier

There used to be a formula for the command and a separate `azdocs-desktop` cask.
`brew update` followed by `brew upgrade` moves both to the new cask. If Homebrew
keeps an old one, remove it and install again:

```sh
brew uninstall azdocs
brew uninstall --cask azdocs-desktop
brew install --cask russmckendrick/tap/azdocs
```

On Windows, the new MSI replaces an earlier MSI. If you used the setup `.exe`,
uninstall that first in *Settings › Apps*. On Linux, remove the `azdocs-desktop`
DEB or RPM package, or delete the AppImage, before installing the new package.
Your configuration, snapshots and stored secrets are kept in every case.

## GitHub Releases

The [latest release](https://github.com/russmckendrick/azdocs/releases/latest)
can be downloaded in a browser or with the
[GitHub CLI](https://cli.github.com/). Every package has a SHA-256 checksum;
`azdocs-checksums.sha256` contains the complete release manifest.

### The command alone

Each release publishes these archives:

| Platform | Asset |
|---|---|
| macOS Apple Silicon | `azdocs-darwin-arm64.tar.gz` |
| macOS Intel | `azdocs-darwin-amd64.tar.gz` |
| Linux x86-64 | `azdocs-linux-amd64.tar.gz` |
| Linux ARM64 | `azdocs-linux-arm64.tar.gz` |
| Windows x86-64 | `azdocs-windows-amd64.zip` |

On macOS or Linux, choose the asset from the table and replace the name in
these commands if necessary. This Apple Silicon example installs into the
per-user `~/.local/bin` directory:

```sh
mkdir -p azdocs-download ~/.local/bin
cd azdocs-download
gh release download --repo russmckendrick/azdocs \
  --pattern 'azdocs-darwin-arm64.tar.gz*'
shasum -a 256 -c azdocs-darwin-arm64.tar.gz.sha256
tar -xzf azdocs-darwin-arm64.tar.gz
install -m 0755 azdocs ~/.local/bin/azdocs
~/.local/bin/azdocs --version
```

Linux can use `sha256sum -c` in place of `shasum -a 256 -c`. Ensure
`~/.local/bin` is on `PATH` if it is not already.

On Windows, use PowerShell to download, verify and extract the x86-64 archive:

```powershell
New-Item -ItemType Directory -Force azdocs-download | Out-Null
Set-Location azdocs-download
gh release download --repo russmckendrick/azdocs `
  --pattern "azdocs-windows-amd64.zip*"
$expected = (Get-Content .\azdocs-windows-amd64.zip.sha256).Split()[0]
$actual = (Get-FileHash .\azdocs-windows-amd64.zip -Algorithm SHA256).Hash.ToLower()
if ($actual -ne $expected) { throw "azdocs checksum mismatch" }
Expand-Archive .\azdocs-windows-amd64.zip -DestinationPath .\azdocs
.\azdocs\azdocs.exe --version
```

Move the extracted directory to a permanent location and add it to the user
`PATH` if `azdocs.exe` should be available in every terminal.

### Desktop packages

| Platform | Assets |
|---|---|
| macOS Apple silicon | Signed and notarized `azdocs-desktop-macos-arm64.dmg` |
| Windows x86-64 | `azdocs-desktop-windows-amd64.msi` |
| Linux x86-64 and ARM64 | `azdocs-desktop-linux-<arch>.deb` and `.tar.gz` |

Download and verify the Apple Silicon DMG before opening it:

```sh
gh release download --repo russmckendrick/azdocs \
  --pattern 'azdocs-desktop-macos-arm64.dmg*'
shasum -a 256 -c azdocs-desktop-macos-arm64.dmg.sha256
open azdocs-desktop-macos-arm64.dmg
```

#### Windows SmartScreen

The Windows installer and the programs in it are signed
with a Certum Open Source code-signing certificate issued to
**Open Source Developer Russell McKendrick** when the release was built with
signing credentials; a release note says which. SmartScreen reputation builds
per file as a release is downloaded, so even a signed installer can show
**Windows protected your PC** for a few days after a release, and an
unsigned one always does. Verify the download's checksum (or its attestation with
`gh attestation verify`), then choose **More info › Run anyway**. The
installed app itself never contacts anything but Azure, the websites you
ask it to capture and, for [new versions](desktop.md#about-and-updates), GitHub.

On Windows, download the MSI together with its matching `.sha256` file, verify
it with `Get-FileHash` as in the example above, then run it. It adds azdocs to
the Start menu and to `PATH`; open a new terminal to use the command.

On Linux, replace `amd64` with `arm64` when appropriate. The
checksum file covers the DEB and the archive:

```sh
gh release download --repo russmckendrick/azdocs \
  --pattern 'azdocs-desktop-linux-amd64.*'
sha256sum -c azdocs-desktop-linux-amd64.sha256
sudo apt install ./azdocs-desktop-linux-amd64.deb
```

The app needs a Vulkan driver; the package recommends Mesa's. On a distribution
without DEB packages, unpack the archive into `/usr/local` or `~/.local`. It needs
WebKitGTK 4.1, Wayland or X11 libraries, and Fontconfig from your distribution.

Keep the included `notices` folder with redistributed copies.

azdocs bundles SQLite and uses rustls, so no system SQLite, OpenSSL or Azure
CLI installation is required. Native secret storage uses macOS Keychain,
Windows Credential Manager or Linux Secret Service. A headless Linux host can
use [environment references](configuration.md#credentials-and-environment-variables)
without a keyring service.

## From source

The command needs Rust 1.92 or newer and your platform's C/C++ linker tools. The
desktop app needs Rust 1.100, and more libraries on Linux.

```sh
git clone https://github.com/russmckendrick/azdocs.git
cd azdocs
cargo install --path cli --locked                  # the command and MCP server
cargo install --path cli --locked --features app   # and the desktop app
```

Cargo installs into its binary directory, normally `~/.cargo/bin` on Unix or
`%USERPROFILE%\.cargo\bin` on Windows. Put that directory on `PATH` if
`azdocs --version` is not found.

For the app on Debian or Ubuntu, install these first:

```sh
sudo apt install pkg-config libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev \
  libx11-xcb-dev libxcb1-dev libfontconfig1-dev libfreetype6-dev libwebkit2gtk-4.1-dev
```

Windows uses WebView2, which is part of Windows 11, and the Microsoft C++ build
tools. macOS needs the Xcode command-line tools. To build a Mac app bundle in
`target/bundle/`, signed for this Mac only:

```sh
./scripts/bundle-macos.sh
```

## Shell completions

Homebrew on an Apple silicon Mac and the DEB package set these up for you.

For zsh, create a completion directory and generate the definition:

```sh
mkdir -p ~/.zfunc
azdocs completions zsh > ~/.zfunc/_azdocs
```

Add `~/.zfunc` to `fpath` before `compinit` in your zsh configuration. For fish:

```sh
mkdir -p ~/.config/fish/completions
azdocs completions fish > ~/.config/fish/completions/azdocs.fish
```

For an existing Bash completion setup, source the generated file from your shell
configuration:

```sh
mkdir -p ~/.local/share/bash-completion/completions
azdocs completions bash > ~/.local/share/bash-completion/completions/azdocs
```

Next: [Configuration](configuration.md)
