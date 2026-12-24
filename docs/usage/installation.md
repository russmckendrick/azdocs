# Installation

[Usage](README.md) · [Getting started](getting-started.md) · [Connect to Azure](configuration.md)

One download gives you the desktop app, the `azdocs` command and the
[server for AI assistants](mcp.md). Find your computer:

| You have | Easiest way | You get |
|---|---|---|
| A Mac with Apple silicon | [Homebrew](#homebrew) or the [disk image](#macos) | App and command |
| A Windows PC | The [installer](#windows) | App and command |
| Debian or Ubuntu | The [DEB package](#linux) | App and command |
| An Intel Mac | [Homebrew](#homebrew) | Command only |
| A server or other Linux | [Homebrew](#homebrew) or an [archive](#the-command-alone) | Command only |

Check it worked:

```sh
azdocs --version
```

## Homebrew

```sh
brew install --cask russmckendrick/tap/azdocs
```

To update: `brew upgrade --cask azdocs`.

## macOS

Download `azdocs-desktop-macos-arm64.dmg` from the
[latest release](https://github.com/russmckendrick/azdocs/releases/latest), open
it and drag **azdocs** to Applications. It is signed and notarised, and
[updates itself](desktop.md#about-and-updates).

The command is inside the app. To type `azdocs` in a terminal:

```sh
sudo ln -s /Applications/azdocs.app/Contents/MacOS/azdocs /usr/local/bin/azdocs
```

## Windows

Download `azdocs-desktop-windows-amd64.msi` from the
[latest release](https://github.com/russmckendrick/azdocs/releases/latest) and run
it. It adds azdocs to the Start menu and your `PATH`; open a new terminal to use
the command.

### Windows SmartScreen

You may see **Windows protected your PC**, especially just after a release.
Windows builds trust in a new file as people download it. If you want to check it
first, [verify the download](#verify-a-download), then choose **More info › Run
anyway**. A release note says if a build is not signed. Signed builds use a Certum
certificate issued to **Open Source Developer Russell McKendrick**.

## Linux

Download `azdocs-desktop-linux-amd64.deb` (or `arm64`) from the
[latest release](https://github.com/russmckendrick/azdocs/releases/latest):

```sh
sudo apt install ./azdocs-desktop-linux-amd64.deb
```

The app needs a Vulkan driver; the package recommends Mesa's. Without `apt`, unpack
`azdocs-desktop-linux-<arch>.tar.gz` into `~/.local` or `/usr/local`; you will
need WebKitGTK 4.1, Fontconfig and Wayland or X11 libraries.

## Desktop packages

All downloads are on the
[releases page](https://github.com/russmckendrick/azdocs/releases/latest):

| Platform | App and command | Command alone |
|---|---|---|
| macOS Apple silicon | `azdocs-desktop-macos-arm64.dmg` | `azdocs-darwin-arm64.tar.gz` |
| macOS Intel | – | `azdocs-darwin-amd64.tar.gz` |
| Windows x86-64 | `azdocs-desktop-windows-amd64.msi` | `azdocs-windows-amd64.zip` |
| Linux x86-64 | `azdocs-desktop-linux-amd64.deb`, `.tar.gz` | `azdocs-linux-amd64.tar.gz` |
| Linux ARM64 | `azdocs-desktop-linux-arm64.deb`, `.tar.gz` | `azdocs-linux-arm64.tar.gz` |

## The command alone

For servers and pipelines. On macOS or Linux, using the
[GitHub CLI](https://cli.github.com/):

```sh
gh release download --repo russmckendrick/azdocs --pattern 'azdocs-linux-amd64.tar.gz*'
sha256sum -c azdocs-linux-amd64.tar.gz.sha256
tar -xzf azdocs-linux-amd64.tar.gz
install -m 0755 azdocs ~/.local/bin/azdocs
```

On Windows, unzip `azdocs-windows-amd64.zip` somewhere permanent and add that
folder to your `PATH`.

## Verify a download

Every download has a `.sha256` file beside it; the Linux app packages share one.
Put it in the same folder, then:

```sh
shasum -a 256 -c azdocs-desktop-macos-arm64.dmg.sha256
```

Use `sha256sum -c` on Linux. In PowerShell:

```powershell
(Get-FileHash .\azdocs-desktop-windows-amd64.msi -Algorithm SHA256).Hash
Get-Content .\azdocs-desktop-windows-amd64.msi.sha256
```

The two should match. Each release also has build provenance, checked with
`gh attestation verify <file> --repo russmckendrick/azdocs`.

## Moving from 0.4 or earlier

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

Next: [Connect to Azure](configuration.md)
