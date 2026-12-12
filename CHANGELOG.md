# Changelog

## 0.1.3 — 2026-12-12

New:
- `--tray`: a tray icon instead of the window, with the same things in its
  menu (status, turning on or off, smooth or snap, and the speeds or snap
  angles to pick from, plus Quit). Works on KDE Plasma and other desktops
  with a StatusNotifier tray. The menu entry has a **Start in the Tray**
  action for it.

Changed:
- No log file unless you ask for one with `--log`. Without it vrturner
  writes nothing to disk but your settings, and prints what it's doing only
  when started from a terminal.

Also: the README's tested games now include Ghost Town Mine Ride &
Shootin' Gallery (with a video), and every package's CI check also starts
the tray icon and checks that only `--log` writes a log.

Install: take the package for your distribution and version, then:
- Arch Linux: `sudo pacman -U vrturner-0.1.3-1-x86_64.pkg.tar.zst`
- Debian 13: `sudo apt install ./vrturner_0.1.3-1.debian13_amd64.deb`
- Ubuntu 24.04: `sudo apt install ./vrturner_0.1.3-1.ubuntu24.04_amd64.deb`
- Ubuntu 26.04: `sudo apt install ./vrturner_0.1.3-1.ubuntu26.04_amd64.deb`
- Fedora 45: `sudo dnf install ./vrturner-0.1.3-1.fc45.x86_64.rpm`

## 0.1.2 — 2026-12-10

Fixed:
- The packages no longer depend on the exact Qt version they were built
  with. The window's QML used to be compiled ahead of time into code that
  calls Qt's private API, which changes with every Qt minor version: a Qt
  update in the distribution (Fedora and Arch do that within a release)
  would have stopped vrturner from installing or starting. The QML is now
  compiled when the window opens. CI checks every package for this.

Install: as for 0.1.1, with the 0.1.2 files:
- Arch Linux: `sudo pacman -U vrturner-0.1.2-1-x86_64.pkg.tar.zst`
- Debian 13: `sudo apt install ./vrturner_0.1.2-1.debian13_amd64.deb`
- Ubuntu 24.04: `sudo apt install ./vrturner_0.1.2-1.ubuntu24.04_amd64.deb`
- Ubuntu 26.04: `sudo apt install ./vrturner_0.1.2-1.ubuntu26.04_amd64.deb`
- Fedora 45: `sudo dnf install ./vrturner-0.1.2-1.fc45.x86_64.rpm`

## 0.1.1 — 2026-12-10

Fixed:
- WiVRn: after a recenter, turning pivoted around some other point instead
  of your head, and could throw you far across the scene. It happened with
  `OXR_RECENTER_STAGE` set, which makes games' room-scale space follow
  recenters. vrturner now measures against the fixed room whatever that
  setting says; games keep it. Confirmed on a Quest 3.
- The eye check no longer reads an idle headset as having canted eyes.

New:
- Packages for Debian 13, Ubuntu 24.04, Ubuntu 26.04 and Fedora 45, besides
  Arch Linux. CI builds each in a clean container of its distribution, then
  installs it in another and opens the window, so a missing dependency
  shows up before release.
- The WiVRn log records sudden head jumps, where the standing and room
  spaces are after each recenter, and the pivot of every turn.

Install: take the package for your distribution and version (each fits only
that one), then:
- Arch Linux: `sudo pacman -U vrturner-0.1.1-1-x86_64.pkg.tar.zst`
- Debian 13: `sudo apt install ./vrturner_0.1.1-1.debian13_amd64.deb`
- Ubuntu 24.04: `sudo apt install ./vrturner_0.1.1-1.ubuntu24.04_amd64.deb`
- Ubuntu 26.04: `sudo apt install ./vrturner_0.1.1-1.ubuntu26.04_amd64.deb`
- Fedora 45: `sudo dnf install ./vrturner-0.1.1-1.fc45.x86_64.rpm`

## 0.1.0 — 2026-12-10

First release.

Turning on the right stick, smooth or snap, for any PC VR game, on SteamVR
and on WiVRn / Monado. It rotates the play space around your head; the game
is not touched. A small window switches turning on or off, smooth or snap,
and the speed or snap angle, remembered per game.

Fixed:
- SteamVR: with vrturner installed as a package, turning did nothing.
  SteamVR runs inside Steam's runtime container, where the system's
  `/usr/share` is not visible, so it couldn't load vrturner's action
  manifest and vrturner never got the stick. vrturner now copies the
  manifest and bindings to `~/.local/share/vrturner/steamvr/` and hands
  SteamVR that copy.

New:
- WiVRn: the log records where the runtime puts the eyes, whether they are
  canted (rotated outwards), and whether the field of view changes while
  running. Both can make games look distorted.

Tested on a Steam Frame, with SteamVR and with WiVRn. Not yet tested on a
Quest 3.

Install on Arch Linux: download the package below and run
`sudo pacman -U vrturner-0.1.0-1-x86_64.pkg.tar.zst` (it replaces
`vrturner-git`), or build it from the attached PKGBUILD with `makepkg -si`.
