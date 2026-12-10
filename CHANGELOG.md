# Changelog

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
