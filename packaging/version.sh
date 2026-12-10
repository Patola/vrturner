#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Prints the version to package a checkout as, and whether it is a release:
#   version.sh <checkout>  ->  "<version> release" or "<version> snapshot"
# With GITHUB_REF=refs/tags/vX.Y.Z it is the release X.Y.Z, which must match
# Cargo.toml. Otherwise the checkout is a snapshot after the version in
# Cargo.toml: <X.Y.Z>+r<commits>.g<hash> (the caller adapts the separator to
# its package format).

set -euo pipefail
src=$1
cargo_ver=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$src/Cargo.toml" | head -n1)
ref=${GITHUB_REF:-}
if [[ $ref == refs/tags/v* ]]; then
  ver=${ref#refs/tags/v}
  if [[ $ver != "$cargo_ver" ]]; then
    echo "tag v$ver, but Cargo.toml says version $cargo_ver" >&2
    exit 1
  fi
  echo "$ver release"
else
  echo "$cargo_ver+r$(git -C "$src" rev-list --count HEAD).g$(git -C "$src" rev-parse --short=7 HEAD) snapshot"
fi
