#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Builds the Arch package from a checkout, as the Package workflow does. Run
# as root in a clean Arch container; makepkg itself runs as a plain user and
# installs the PKGBUILD's dependencies, so a missing one fails the build.
#
#   ci-build.sh <checkout> <output dir>
#
# With GITHUB_REF=refs/tags/vX.Y.Z it builds that release: the version must
# match Cargo.toml and have a CHANGELOG.md section, and makepkg builds from
# GitHub's tarball for the tag, whose checksum goes into the PKGBUILD it
# outputs. Otherwise it builds the checkout itself, as X.Y.Z.rN.gHASH.
#
# Output: the package, PKGBUILD, SHA256SUMS and release-notes.md.

set -euo pipefail

src=$(realpath "$1")
out=$(realpath -m "$2")
mkdir -p "$out"

cargo_ver=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$src/Cargo.toml" | head -n1)
ref=${GITHUB_REF:-}
if [[ $ref == refs/tags/v* ]]; then
  ver=${ref#refs/tags/v}
  if [[ $ver != "$cargo_ver" ]]; then
    echo "tag v$ver, but Cargo.toml says version $cargo_ver" >&2
    exit 1
  fi
  release=1
else
  ver="$cargo_ver.r$(git -C "$src" rev-list --count HEAD).g$(git -C "$src" rev-parse --short=7 HEAD)"
  release=0
fi
echo "building vrturner $ver ($([[ $release == 1 ]] && echo release || echo snapshot))"

# Release notes: the CHANGELOG.md section for this version.
if ! awk -v v="$cargo_ver" '
       /^## / { if (found) exit; if ($2 == v) { found = 1; next } }
       found  { print }
       END    { if (!found) exit 1 }' "$src/CHANGELOG.md" | sed '/./,$!d' > "$out/release-notes.md"; then
  if [[ $release == 1 ]]; then
    echo "CHANGELOG.md has no '## $cargo_ver' section" >&2
    exit 1
  fi
  echo "(CHANGELOG.md has no section for $cargo_ver yet.)" > "$out/release-notes.md"
fi

id builder &>/dev/null || useradd --create-home builder
echo 'builder ALL=(root) NOPASSWD: /usr/bin/pacman' > /etc/sudoers.d/builder
work=/home/builder/build
rm -rf "$work"
mkdir -p "$work"
cp "$src/packaging/arch/release/PKGBUILD" "$work/"
sed -i "s/^pkgver=.*/pkgver=$ver/" "$work/PKGBUILD"
if [[ $release == 1 ]]; then
  chown -R builder: "$work"
  # Downloads GitHub's tarball for the tag and records its checksum.
  sums=$(sudo -u builder bash -c "cd '$work' && makepkg --geninteg 2>/dev/null")
  [[ $sums == sha256sums=* ]] || { echo "no checksum from makepkg: $sums" >&2; exit 1; }
  sed -i "s|^sha256sums=.*|$sums|" "$work/PKGBUILD"
else
  # The checkout, under the name the PKGBUILD's source expects.
  git -C "$src" archive --format=tar.gz --prefix="vrturner-$ver/" -o "$work/vrturner-$ver.tar.gz" HEAD
  chown -R builder: "$work"
fi

sudo -u builder bash -c "cd '$work' && makepkg --syncdeps --noconfirm --cleanbuild"

pkgs=("$work"/vrturner-"$ver"-*.pkg.tar.zst)
[[ -e ${pkgs[0]} ]] || { echo "makepkg made no package" >&2; exit 1; }
pacman -Qip "${pkgs[@]}"
pacman -Qlp "${pkgs[@]}"
cp "${pkgs[@]}" "$work/PKGBUILD" "$out/"
(cd "$out" && sha256sum -- *.pkg.tar.zst PKGBUILD > SHA256SUMS && cat SHA256SUMS)
