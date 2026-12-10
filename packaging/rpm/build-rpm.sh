#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Builds vrturner's RPM in a clean Fedora container, as root:
#   build-rpm.sh <checkout> <output dir>
# It vendors the Rust crates first, so rpmbuild itself works offline, and
# uses Fedora's own OpenVR (openvr-devel).

set -euo pipefail
src=$(realpath "$1")
out=$(realpath -m "$2")
mkdir -p "$out"

dnf -y -q install rpm-build git cargo rust gcc-c++ openvr-devel qt6-qtbase-devel qt6-qtdeclarative-devel
read -r ver kind < <("$src/packaging/version.sh" "$src")
rpmver=${ver/+/^}   # RPM: '^' sorts after the release, as '+r…' does elsewhere
. /etc/os-release
echo "building vrturner $rpmver ($kind) on $PRETTY_NAME"

top=$(mktemp -d)
mkdir -p "$top/SOURCES" "$top/SPECS"
git -C "$src" archive --format=tar.gz --prefix=vrturner-src/ -o "$top/SOURCES/vrturner-src.tar.gz" HEAD
vendor=$(mktemp -d)
(cd "$src" && cargo vendor --locked "$vendor/vendor" >/dev/null)
tar -C "$vendor" -czf "$top/SOURCES/vrturner-vendor.tar.gz" vendor
cp "$src/packaging/rpm/vrturner.spec" "$top/SPECS/"
rpmbuild -bb --define "_topdir $top" --define "ver $rpmver" "$top/SPECS/vrturner.spec"

cp "$top"/RPMS/*/vrturner-*.rpm "$out/"
for rpm in "$out"/*.rpm; do
  rpm -qip "$rpm"
  echo "requires:"; rpm -qp --requires "$rpm" | sed 's/^/  /'
  rpm -qlp "$rpm"
done
