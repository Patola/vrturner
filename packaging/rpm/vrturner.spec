# SPDX-License-Identifier: GPL-3.0-or-later
#
# Built by packaging/rpm/build-rpm.sh, which passes the version (ver) and
# makes both sources: the source tree and its vendored Rust crates, so the
# build itself needs no network.

%global debug_package %{nil}
# No LTO for the C++ parts (OpenVR layer, CXX-Qt, src/app.cpp): they end up
# in static archives that rustc links with --as-needed, and GCC's LTO objects
# only show their references to Qt Widgets after the linker has passed it
# (as in the Arch PKGBUILDs, options=('!lto')).
%global _lto_cflags %{nil}

Name:           vrturner
Version:        %{ver}
Release:        1%{?dist}
Summary:        Smooth or snap turning on the right stick for any PC VR game
# vrturner is GPL-3.0-or-later; the Rust crates linked into it are MIT or
# Apache-2.0 (see Cargo.lock in the source).
License:        GPL-3.0-or-later
URL:            https://github.com/Patola/vrturner
Source0:        vrturner-src.tar.gz
Source1:        vrturner-vendor.tar.gz

BuildRequires:  cargo
BuildRequires:  gcc-c++
BuildRequires:  openvr-devel
BuildRequires:  qt6-qtbase-devel
BuildRequires:  qt6-qtdeclarative-devel
BuildRequires:  rust
# The OpenXR loader is loaded at run time, so it isn't found automatically.
Requires:       openxr-libs
Requires:       hicolor-icon-theme
# QML modules (QtQuick, Controls, Layouts) used by the window.
Requires:       qt6-qtdeclarative
Suggests:       steam

%description
vrturner turns you in PC VR games that can't turn, or can only snap-turn,
with the right controller's stick, on SteamVR and on WiVRn / Monado. It
rotates the play space around your head; the game is not touched. A small
window switches turning on or off, smooth or snap, and the speed or snap
angle, remembered per game.

%prep
%autosetup -n vrturner-src
tar -xzf %{SOURCE1}
mkdir -p .cargo
cat > .cargo/config.toml <<'CARGO'
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
CARGO

%build
export QMAKE=%{_bindir}/qmake6
cargo build --release --offline --locked

%check
export QMAKE=%{_bindir}/qmake6
cargo test --release --offline --locked

%install
install -Dm755 target/release/vrturner %{buildroot}%{_bindir}/vrturner
install -Dm644 resources/*.json -t %{buildroot}%{_datadir}/vrturner/
install -Dm644 data/vrturner.desktop %{buildroot}%{_datadir}/applications/vrturner.desktop
for size in 16 22 24 32 48 64 128 256 512; do
  install -Dm644 data/icons/hicolor/${size}x${size}/apps/vrturner.png \
    %{buildroot}%{_datadir}/icons/hicolor/${size}x${size}/apps/vrturner.png
done

%files
%license LICENSE
%doc README.md CHANGELOG.md
%{_bindir}/vrturner
%{_datadir}/vrturner/
%{_datadir}/applications/vrturner.desktop
%{_datadir}/icons/hicolor/*/apps/vrturner.png
