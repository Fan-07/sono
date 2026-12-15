#!/usr/bin/env bash
# Builds the Arch package for a release tag (used by the release workflow, but runs anywhere
# makepkg does): ./build-release.sh v1.2.3
set -euo pipefail
ver="${1#v}"
cd "$(dirname "$0")"
sed -i "s/^pkgver=.*/pkgver=$ver/; s/^pkgrel=.*/pkgrel=1/" PKGBUILD
# fresh checksums for this version's files
sums="$(makepkg -g 2>/dev/null)"
SUMS="$sums" perl -0pi -e 's/sha256sums=\(.*?\)/$ENV{SUMS}/s' PKGBUILD
makepkg -f -d --noconfirm   # -d: the runtime libraries aren't needed just to pack it
