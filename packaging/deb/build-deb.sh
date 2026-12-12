#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Builds vrturner's .deb in a clean Debian or Ubuntu container, as root:
#   build-deb.sh <checkout> <output dir>
# The package is named after the distribution it was built on
# (vrturner_<version>-1.debian13_amd64.deb) and only fits that one.
#
# Rust comes from rustup (Ubuntu 24.04's is too old for edition 2024), and
# OpenVR is built here and linked statically (Debian 13 has no OpenVR
# package; Ubuntu 24.04's is old). The library dependencies are worked out
# by dpkg-shlibdeps; what it can't see (the OpenXR loader, loaded at run
# time, and Qt's QML modules, including Qt.labs.platform for the tray icon,
# and platform plugins) is listed here.

set -euo pipefail
src=$(realpath "$1")
out=$(realpath -m "$2")
mkdir -p "$out"

. /etc/os-release
dist="${ID}${VERSION_ID}"
read -r ver kind < <("$src/packaging/version.sh" "$src")
debver="$ver-1~$dist"
echo "building vrturner $debver ($kind) on $PRETTY_NAME"

export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends \
  build-essential ca-certificates cmake curl dpkg-dev git \
  qmake6 qt6-base-dev qt6-base-dev-tools qt6-declarative-dev qt6-declarative-dev-tools >/dev/null

if [[ ! -x $HOME/.cargo/bin/cargo ]]; then
  curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable >/dev/null
fi
. "$HOME/.cargo/env"
rustc --version

openvr=/opt/openvr-static
"$src/packaging/openvr/build-static.sh" "$openvr"

export OPENVR_STATIC_DIR=$openvr QMAKE=/usr/bin/qmake6
(cd "$src" && cargo build --release --locked && cargo test --release --locked)

# The package's files.
root=$(mktemp -d)/vrturner
install -Dm755 "$src/target/release/vrturner" "$root/usr/bin/vrturner"
strip --strip-unneeded "$root/usr/bin/vrturner"
install -Dm644 "$src"/resources/*.json -t "$root/usr/share/vrturner/"
install -Dm644 "$src/data/vrturner.desktop" "$root/usr/share/applications/vrturner.desktop"
for size in 16 22 24 32 48 64 128 256 512; do
  install -Dm644 "$src/data/icons/hicolor/${size}x${size}/apps/vrturner.png" \
    "$root/usr/share/icons/hicolor/${size}x${size}/apps/vrturner.png"
done
doc="$root/usr/share/doc/vrturner"
install -Dm644 "$src/README.md" "$src/CHANGELOG.md" -t "$doc/"
{
  cat <<'COPYRIGHT'
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: vrturner
Source: https://github.com/Patola/vrturner

Files: *
Copyright: Cláudio "Patola" Sampaio
License: GPL-3.0-or-later
 On Debian systems the full text is in /usr/share/common-licenses/GPL-3.

Files: (statically linked) OpenVR API library, https://github.com/ValveSoftware/openvr
License: BSD-3-Clause
COPYRIGHT
  sed 's/^/ /; s/^ $/ ./' "$openvr/LICENSE.openvr"
  cat <<'COPYRIGHT'

Files: (statically linked) Rust crates from crates.io
License: MIT or Apache-2.0, per crate (see Cargo.lock in the source)
COPYRIGHT
} > "$doc/copyright"

# Dependencies: the libraries the binary links, plus what is loaded at run time.
deps=$(mktemp -d)
mkdir -p "$deps/debian"
printf 'Source: vrturner\n\nPackage: vrturner\nArchitecture: any\n' > "$deps/debian/control"
shlibs=$(cd "$deps" && dpkg-shlibdeps -O -e "$root/usr/bin/vrturner" | sed -n 's/^shlibs:Depends=//p')
runtime="libopenxr-loader1, hicolor-icon-theme, qt6-qpa-plugins, qml6-module-qtquick, qml6-module-qtquick-controls, qml6-module-qtquick-layouts, qml6-module-qtquick-templates, qml6-module-qtquick-window, qml6-module-qtqml-workerscript, qml6-module-qt-labs-platform"

arch=$(dpkg --print-architecture)
mkdir -p "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<CONTROL
Package: vrturner
Version: $debver
Architecture: $arch
Maintainer: Cláudio "Patola" Sampaio <https://github.com/Patola>
Installed-Size: $(du -sk --apparent-size --exclude=DEBIAN "$root" | cut -f1)
Depends: $shlibs, $runtime
Recommends: qt6-wayland
Suggests: steam
Section: games
Priority: optional
Homepage: https://github.com/Patola/vrturner
Description: smooth or snap turning on the right stick for any PC VR game
 vrturner turns you in PC VR games that can't turn, or can only snap-turn,
 with the right controller's stick, on SteamVR and on WiVRn / Monado. It
 rotates the play space around your head; the game is not touched. A small
 window switches turning on or off, smooth or snap, and the speed or snap
 angle, remembered per game.
CONTROL

# The file name uses '.' where the version has '~': GitHub renames release
# assets with '~' (to '.'), and the checksums must name the files as
# published. The version inside the package keeps '~', which apt sorts by.
deb="$out/vrturner_${debver//\~/.}_$arch.deb"
dpkg-deb --root-owner-group --build "$root" "$deb" >/dev/null
dpkg-deb --info "$deb"
dpkg-deb --contents "$deb"
