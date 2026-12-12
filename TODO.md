# TODO

## Packaging

- [x] Arch Linux: `packaging/arch/PKGBUILD` (`vrturner-git`, built from GitHub).
- [x] CI: GitHub Actions builds, tests and packages every push in an Arch
      container; a `vX.Y.Z` tag publishes a release with the package
      (`packaging/arch/release/PKGBUILD`).
- [x] AUR: `vrturner` (releases) and `vrturner-git`. Updated by hand per
      release, in /dados/git/aur/vrturner (see the workflow's header).
- [x] Ubuntu 24.04, Ubuntu 26.04, Debian 13 (`packaging/deb`, binary .deb
      per distribution, OpenVR linked statically)
- [x] Fedora 45 (`packaging/rpm`)
- [ ] Official repositories / PPA / COPR instead of release downloads.

Things to check for those:
- Rust: the crate uses edition 2024 (Rust 1.85 or newer); older distribution
  toolchains may need a newer `rustc`/`cargo` to build.
- Qt: the oldest Qt 6 that CXX-Qt 0.10 and the QML here work with, against
  each distribution's Qt 6 (Ubuntu 24.04 ships an early Qt 6).
- OpenVR SDK (`libopenvr_api.so` and headers) and the OpenXR loader
  (`libopenxr_loader.so.1`): package names on each distribution.
- Install layout, as in the PKGBUILD: binary in `/usr/bin`, SteamVR action
  manifest and bindings in `/usr/share/vrturner/`, `vrturner.desktop`, and
  hicolor icons.

## Testing

- [x] Quest 3 on WiVRn and on SteamVR: turning and bindings (see the README's
      tested games).
- [ ] The window in a headset: through WayVR on WiVRn, through passthrough on
      SteamVR.
- [ ] Starting vrturner before SteamVR or WiVRn, and the runtime restarting.
- [ ] Taking the turn out on exit, on WiVRn.
- [ ] A UEVR game (e.g. Still Wakes the Deep), on both runtimes.
- [ ] A snap-only game with its own turning switched off; a game with slow
      smooth turning.
- [ ] Coexistence with OVR Advanced Settings on SteamVR, and with a WayVR
      space drag on WiVRn.

## Ideas

- ~~Tray icon where the desktop has one (on/off, mode, presets).~~ Done:
  `--tray`.
- A way to change settings in the headset on SteamVR without the desktop
  (an overlay, or a controller chord).
- Replacing a game's own stick turning instead of adding to it (needs
  blocking the stick inside the game process).
- Comfort vignette while turning.
