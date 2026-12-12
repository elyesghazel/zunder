#!/bin/sh
# Pin the package-manager files to a published release:
#   packaging/update-packages.sh 0.6.0
#
# Rewrites version and sha256 in packaging/aur (both PKGBUILDs + .SRCINFO), packaging/winget and
# packaging/homebrew from the files on the GitHub release. Pushes and submits nothing: the steps
# to publish are in docs/installation.md. Run it after release.yml has published the release.
set -eu
cd "$(dirname "$0")"
ver="${1:?usage: packaging/update-packages.sh <version>, e.g. 0.6.0}"
ver="${ver#v}"
rel=https://github.com/elyesghazel/zunder/releases/download/v$ver
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

sum() { curl -fsSL -A zunder-packaging "$1" -o "$tmp/f" && sha256sum "$tmp/f" | cut -d' ' -f1; }

# AUR: aur/update.sh pins both PKGBUILDs and writes .SRCINFO (needs docker); --dry-run = no push
./aur/update.sh "$ver" --dry-run

# winget
exe=$(sum "$rel/zunder-windows-setup.exe" | tr a-f A-F)
date=$(curl -fsSL -A zunder-packaging "https://api.github.com/repos/elyesghazel/zunder/releases/tags/v$ver" \
    | sed -n 's/.*"published_at": *"\([0-9-]*\)T.*/\1/p' | head -1)
for f in winget/*.yaml; do
    sed -i "s/^PackageVersion:.*/PackageVersion: $ver/; s#/releases/tag/v[0-9.]*#/releases/tag/v$ver#" "$f"
done
sed -i "s#/releases/download/v[0-9.]*/#/releases/download/v$ver/#; s/^\( *InstallerSha256:\).*/\1 $exe/; s/^ReleaseDate:.*/ReleaseDate: $date/" \
    winget/ElyesGhazel.zunder.installer.yaml

# Homebrew cask
dmg=$(sum "$rel/zunder-$ver-macos-arm64.dmg")
sed -i "s/^  version \".*\"/  version \"$ver\"/; s/^  sha256 \".*\"/  sha256 \"$dmg\"/" homebrew/zunder.rb

echo "pinned $ver: AUR, winget (sha256 $exe), Homebrew (sha256 $dmg)"
echo "next: git add -u packaging, commit, then publish as described in docs/installation.md"
