# Installation

The quick way, on any distro:

```sh
curl -fsSL https://raw.githubusercontent.com/elyesghazel/zunder/main/get.sh | sh
```

| Option | What it does |
|--------|--------------|
| `… \| sh` | install or update, then run `zunder setup` |
| `… \| sh -s -- --no-setup` | install or update only |
| `… \| sh -s -- --uninstall` | remove zunder; your config stays |
| `ZUNDER_BIN_DIR=/path … \| sh` | where the binary goes on non-Arch distros (default `~/.local/bin`) |

Arch gets the release package through pacman. Everything else gets the binary built on
Debian 13, which needs glibc 2.41+ (Debian 13, Ubuntu 25.04, Fedora 42, openSUSE Tumbleweed or
newer) plus gtk4 and gtk4-layer-shell from the distro; the script checks both and prints the
install command. Downloads are checked against the release's `SHA256SUMS`.

The sections below are the manual ways.

zunder needs Hyprland, GTK 4.14 or newer and gtk4-layer-shell. Everything else is optional.

| Dependency | Needed for | Arch package |
|------------|------------|--------------|
| `gtk4` (4.14+) | the UI | `gtk4` |
| `gtk4-layer-shell` | the overlay | `gtk4-layer-shell` |
| `wl-clipboard` | copying results | `wl-clipboard` |
| a Nerd Font | glyphs, the default font | `ttf-jetbrains-mono-nerd` |
| `grim` 1.5+ | window previews in ALT+TAB | `grim` |
| `cliphist` | clipboard history | `cliphist` |
| `fd` | file search | `fd` |
| `curl` | exchange rates | `curl` |

## Platforms

zunder is built for Hyprland first. The same code also builds on macOS and Windows (CI checks all
three on every push), with these parts working there so far:

| | Linux (Hyprland) | macOS | Windows |
|---|---|---|---|
| launcher, search, calculator, conversion, time, emoji, files, plugins, themes, settings | ✓ | ✓ | ✓ |
| apps | ✓ `.desktop` | ✓ `.app` bundles | ✓ Start menu, with their icons |
| open with a key | ✓ any Hyprland bind | ✓ Option+Space | ✓ ALT+SPACE (and Ctrl+Alt+Space) |
| lock, sleep, restart, shut down | ✓ | ✓ | ✓ |
| full-screen overlay with backdrop | ✓ | borderless window | borderless window, centered |
| ALT+TAB switcher and previews | ✓ | — (⌘Tab is built in) | — (Alt+Tab is built in) |
| tray icon | ✓ | ✓ menu bar | ✓ notification area |
| global shortcuts (Ctrl+B) | ✓ | ✓ | ✓ |
| clipboard history | ✓ cliphist | ✓ | ✓ |
| install | one-line installer, Arch package | `.dmg` | `zunder-windows-setup.exe` |
| updates from the start screen | ✓ | opens the download | ✓ downloads and installs |

## Arch Linux: release package

Every [release](https://github.com/elyesghazel/zunder/releases) has a prebuilt package:

```sh
sudo pacman -U https://github.com/elyesghazel/zunder/releases/download/v0.1.0/zunder-0.1.0-1-x86_64.pkg.tar.zst
sudo pacman -S --needed grim cliphist ttf-jetbrains-mono-nerd   # optional extras
```

## Arch Linux: build the package yourself

The PKGBUILD is in [`packaging/arch`](../packaging/arch/PKGBUILD). It builds the tagged release
from source and runs the tests:

```sh
git clone https://github.com/elyesghazel/zunder
cd zunder/packaging/arch
makepkg -si
```

## Any distro: release tarball

The tarball has a binary linked against the system GTK, so you still need gtk4 and
gtk4-layer-shell from your distro.

```sh
curl -LO https://github.com/elyesghazel/zunder/releases/download/v0.1.0/zunder-0.1.0-x86_64-linux.tar.gz
tar xf zunder-0.1.0-x86_64-linux.tar.gz
cd zunder-0.1.0
./install.sh --plugins      # binary to ~/.local/bin, example plugins linked
```

Fedora: `sudo dnf install gtk4 gtk4-layer-shell`. On Debian and Ubuntu, check that your release
has GTK 4.14+ and packages gtk4-layer-shell (`apt search gtk4-layer-shell`); older releases
don't.

## macOS

Apple Silicon only for now. The easiest way, with no Gatekeeper warning:

```sh
curl -fsSL https://raw.githubusercontent.com/elyesghazel/zunder/main/get.sh | sh
```

It installs `zunder.app` to `/Applications` (or `~/Applications`) and a `zunder` command to
`~/.local/bin`. Run it again to update, `… | sh -s -- --uninstall` to remove it.

Or download `zunder-<version>-macos-arm64.dmg` from the
[latest release](https://github.com/elyesghazel/zunder/releases/latest) and drag `zunder` to
Applications. zunder isn't notarized by Apple (that needs a paid developer account), so the first
start is blocked: System Settings → Privacy & Security → **Open Anyway**. Or once in a terminal:
`xattr -dr com.apple.quarantine /Applications/zunder.app`.

Option+Space opens zunder from anywhere while it runs. If another app already has Option+Space,
zunder says so on start; bind `zunder toggle` to a key yourself then (skhd, Raycast…). The window
switcher and previews don't exist on macOS: ⌘Tab is built in.

## Windows

Download [zunder-windows-setup.exe](https://github.com/elyesghazel/zunder/releases/latest/download/zunder-windows-setup.exe)
(about 16 MB) and run it. Until a release is signed and its signature has built up reputation,
SmartScreen can warn: **More info → Run anyway**. The installer lists what zunder sends over the
network before it installs.

Code signing: free code signing provided by [SignPath.io](https://about.signpath.io), certificate
by [SignPath Foundation](https://signpath.org). See the [code signing policy](code-signing.md).

- Installs for your user only, to `%LOCALAPPDATA%\Programs\zunder`, so no admin is needed.
- Options: start with Windows, Ctrl+Alt+Space on the Start menu entry, desktop shortcut.
- **ALT+SPACE** opens zunder (zunder registers it itself; if another program has it, use
  Ctrl+Alt+Space).
- **Win+V** opens zunder's clipboard history instead of the Windows panel (Settings → General
  turns that off).
- File search works out of the box: `fd` comes with the installer.
- Uninstall from Settings → Apps.
- Updates: when a new version is out, the start screen says so. Enter downloads the installer
  and starts it: it shows its progress, closes zunder and starts it again. If the download
  fails, the release page opens instead.

Without the window switcher and previews: Windows has its own Alt+Tab. A portable zip
(`zunder-<version>-windows-x86_64.zip`) is on the release page too: unzip it anywhere and run
`zunder.cmd`; `zunder-debug.cmd` shows errors in a console.

## Package managers

These are the maintainer steps to publish a release to each package manager. Nothing here runs
by itself. After `release.yml` has published a release, pin all three to it:

```sh
packaging/update-packages.sh 0.6.0     # versions + sha256 in packaging/aur, winget, homebrew
git add -u packaging && git commit -m "build(packaging): pin 0.6.0"
```

**AUR** (`zunder` builds from source, `zunder-bin` uses the release binary). Needs an AUR account
and the SSH key in `~/.ssh/aur`. The first time, the AUR creates each package on the first push:

```sh
packaging/aur/update.sh 0.6.0          # pins, writes .SRCINFO, pushes both packages
```

**winget.** The three files in `packaging/winget` are the manifest. Either let wingetcreate
open the pull request:

```powershell
wingetcreate submit packaging\winget     # asks for a GitHub token with public_repo
```

or fork [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs), copy the three files
to `manifests/e/ElyesGhazel/zunder/<version>/` and open a pull request. Check them first with
`winget validate packaging\winget`. After it is merged, `winget install ElyesGhazel.zunder` works.
Later releases: `wingetcreate update ElyesGhazel.zunder -v <version> -u <installer-url> -s -t <token>`
does the same in one step.

**Homebrew.** A cask needs a tap, a GitHub repo named `homebrew-zunder` (create it empty once).
Put the cask in its `Casks` folder:

```sh
git clone https://github.com/elyesghazel/homebrew-zunder && cd homebrew-zunder
mkdir -p Casks && cp ../zunder/packaging/homebrew/zunder.rb Casks/
git add Casks/zunder.rb && git commit -m "zunder 0.6.0" && git push
```

Users then run `brew install --cask elyesghazel/zunder/zunder`. The cask tells them that the app
isn't notarized and how to open it anyway. Test it on a Mac first with
`brew audit --cask --online ./zunder.rb` and `brew install --cask ./zunder.rb`.

## From source

```sh
sudo pacman -S --needed rust gtk4 gtk4-layer-shell wl-clipboard   # or your distro's equivalents
git clone https://github.com/elyesghazel/zunder
cd zunder
./install.sh --plugins
```

`install.sh` builds with `cargo build --release` and copies the binary to `~/.local/bin`. Make
sure that's in your `PATH`, and in the `PATH` Hyprland sees.

## Check it

```sh
zunder --version
zunder              # starts the daemon if needed and opens the launcher
```

Then go to [Setup](setup.md) to bind the keys.

## Updating

When a new version is out, zunder's start screen says "zunder X is out" (it checks GitHub once
a day; `update_check = false` turns that off). Press Enter on it: a terminal runs the install
line again, which updates zunder (on Arch through pacman, so it asks for your password) and
restarts the running daemon, so the new version is live right away.

By hand it's the same line: `curl -fsSL https://raw.githubusercontent.com/elyesghazel/zunder/main/get.sh | sh`.
From source: `git pull && ./install.sh`, then `zunder quit` and start `zunder server` again.

## Uninstalling

```sh
sudo pacman -R zunder           # package
./install.sh --remove           # source / tarball install
```

Your settings stay in `~/.config/zunder` and the history in `~/.local/share/zunder`. Delete those
too for a clean slate, and remove the zunder lines from your Hyprland config.
