#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Builds Valve's OpenVR API library (libopenvr_api, BSD-3-Clause) as a static
# library with its headers, for distributions without a usable OpenVR
# package:   build-static.sh <prefix>
# Then build vrturner with OPENVR_STATIC_DIR=<prefix>. Needs curl, cmake and
# a C++ compiler. The licence ends up in <prefix>/LICENSE.openvr.

set -euo pipefail
prefix=$(realpath -m "$1")
version=2.18.4
sha256=1c26aedd0f65f70e654cbf8bc6cee1cec7d9047c240ae8cb0bb86ac7f0bc4462

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
curl -sSfL -o "$work/openvr.tar.gz" "https://github.com/ValveSoftware/openvr/archive/refs/tags/v$version.tar.gz"
echo "$sha256  $work/openvr.tar.gz" | sha256sum -c --quiet
# Only what the library build needs; the tarball also carries large prebuilt
# binaries and samples.
tar -xzf "$work/openvr.tar.gz" -C "$work" \
  "openvr-$version/CMakeLists.txt" "openvr-$version/src" "openvr-$version/headers" "openvr-$version/LICENSE"
cmake -S "$work/openvr-$version" -B "$work/build" -DCMAKE_BUILD_TYPE=Release \
  -DBUILD_SHARED=OFF -DUSE_LIBCXX=OFF -DCMAKE_POSITION_INDEPENDENT_CODE=ON \
  -DCMAKE_INSTALL_PREFIX="$prefix" >/dev/null
cmake --build "$work/build" -j"$(nproc)" >/dev/null
cmake --install "$work/build" >/dev/null
install -Dm644 "$work/openvr-$version/LICENSE" "$prefix/LICENSE.openvr"
ls "$prefix/lib/libopenvr_api.a" "$prefix/include/openvr/openvr.h"
echo "OpenVR $version (static) in $prefix"
