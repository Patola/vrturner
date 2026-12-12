#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Installs a vrturner package in a clean container of its distribution, with
# the distribution's own package manager (which pulls in its dependencies),
# then opens the window on a virtual X display and saves a picture of it:
#   smoke-test.sh <package file> <picture.png>
# A missing library, QML module or Qt plugin fails here.

set -euo pipefail
pkg=$(realpath "$1")
shot=$(realpath -m "$2")

case $pkg in
  *.deb)
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq
    apt-get install -y -qq "$pkg" xvfb xauth >/dev/null ;;
  *.rpm)
    dnf -y -q install "$pkg" xorg-x11-server-Xvfb xorg-x11-xauth ;;
  *.pkg.tar.zst)
    # A clean Arch container has no fonts at all (desktops do); without
    # one the window's text is empty boxes.
    pacman -Syu --noconfirm --needed xorg-server-xvfb xorg-xauth ttf-dejavu >/dev/null
    pacman -U --noconfirm "$pkg" >/dev/null ;;
  *) echo "unknown package type: $pkg" >&2; exit 1 ;;
esac

if ldd /usr/bin/vrturner | grep "not found"; then
  echo "missing libraries" >&2
  exit 1
fi
# Qt's private API changes with every Qt minor version; a binary that uses
# it breaks when the distribution updates Qt. (qmlcachegen's output did.)
if grep -aq '_PRIVATE_API' /usr/bin/vrturner; then
  echo "vrturner uses Qt's private API:" >&2
  grep -ao 'Qt_[0-9.]*_PRIVATE_API' /usr/bin/vrturner | sort -u >&2
  exit 1
fi
test -f /usr/share/vrturner/actions.json
test -f /usr/share/applications/vrturner.desktop

export QT_QPA_PLATFORM=xcb QT_QUICK_BACKEND=software QT_FORCE_STDERR_LOGGING=1
VRTURNER_SNAPSHOT="$shot" timeout 60 xvfb-run -a /usr/bin/vrturner
size=$(stat -c %s "$shot")
echo "window picture: $shot ($size bytes)"
# With its text the picture is about 12 KB; with no font (empty boxes for
# every letter) about 2.6 KB, and smaller still when blank.
[[ $size -gt 6000 ]]

# The tray icon (--tray): its QML must load, so vrturner keeps running
# until it is stopped (timeout's 124); a QML error ends it at once (1).
# There's no tray on the virtual display; the icon just isn't shown.
rc=0
xvfb-run -a timeout 8 /usr/bin/vrturner --tray --log 2> tray.err || rc=$?
cat tray.err
if [[ $rc -ne 124 ]] || grep -q "couldn't be loaded" tray.err; then
  echo "the tray icon didn't start (exit $rc)" >&2
  exit 1
fi

# A log file only with --log: the window run above must not have written
# one, the tray run (--log) must have.
logs=("$HOME"/.local/state/vrturner/run-*.log)
if [[ ${#logs[@]} -ne 1 || ! -s ${logs[0]} ]]; then
  echo "expected exactly one log file (from the --log run), found: ${logs[*]}" >&2
  exit 1
fi
echo "log file (from --log only): ${logs[0]}"
