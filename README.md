# vrturner

Smooth or snap turning on the right stick, for any PC VR game, on SteamVR and
WiVRn. It rotates the play space around your head instead of asking the game
to turn, so it works the same in every game, needs no mods or per-game
bindings, and the game itself is not touched.

## What it's for

- **Games that can't turn at all.** Many older VR games were made for room
  scale and Vive wands and have no stick turning on modern controllers (DOOM
  VFR, for example). Flatscreen games played in VR through mods such as UEVR
  often have the same problem.
- **Games that only snap-turn.** If the game lets you switch its own turning
  off, vrturner gives it smooth turning instead, at the speed you choose.
- **Games whose smooth turning is too slow.** vrturner's turn adds to the
  game's own, so a game that turns at a crawl becomes comfortable; set the
  speed in vrturner to taste.
- **Your comfort settings, per game.** Smooth or snap, the speed or the snap
  angle, and on or off, all remembered per game and changeable from inside
  the headset.

The game still receives the stick as usual. Games without turning normally
ignore sideways pushes of the right stick, so the two don't get in each
other's way; in games that do turn with it, the turns add up.

Status: **early.** Two backends, SteamVR and WiVRn / Monado, both tested on a
Steam Frame and a Quest 3 in the games below. The window in a headset is not
tested yet. Both backends log whether other apps change the play space, to
show how they coexist with OVR Advanced Settings and WayVR.

## Tested games

Games (and mods) confirmed to work with vrturner, and what it gives them:

| Game (or mod) | Steam app | Headsets | Streaming software | What vrturner adds |
|---|---|---|---|---|
| Dark Legion VR | [598690](https://store.steampowered.com/app/598690/) | Quest 3, Steam Frame | SteamVR, WiVRn | Turning, which the game doesn't have |
| DOOM VFR | [650000](https://store.steampowered.com/app/650000/) | Quest 3, Steam Frame | SteamVR, WiVRn | Turning, which the game doesn't have |
| House Flipper VR | [1194700](https://store.steampowered.com/app/1194700/) | Quest 3, Steam Frame | SteamVR, WiVRn | Faster turning: it adds to the game's own, which is too slow |
| Ghost Town Mine Ride & Shootin' Gallery | [459010](https://store.steampowered.com/app/459010/) | Quest 3, Steam Frame | SteamVR, WiVRn | Stick turning: the game's only way to turn is physically (it moves you where a flashlight points, on the trigger); with vrturner it becomes passable ([video](https://youtu.be/P25JPSIaFys)) |
| FPS Infinite | [1256380](https://store.steampowered.com/app/1256380/) | Steam Frame | SteamVR | Turning, which the game doesn't have |
| Scanner Sombre | [475190](https://store.steampowered.com/app/475190/) | Steam Frame | SteamVR | Turning, which the game doesn't have. The game's VR mode is experimental and needs [Proton Renegade](https://github.com/Patola/Proton/tree/proton-renegade) |
| Forklift Driving Simulator VR | [3450710](https://store.steampowered.com/app/3450710/) | Steam Frame | SteamVR | Faster smooth turning: the game's options cover only snap turning; with that off, it turns smoothly but very slowly, with no speed setting. vrturner adds to it, which makes it comfortable |

Tried another game? Open an issue or a pull request with the same details:
the game (or mod, e.g. a UEVR-modded flatscreen game), its Steam app ID if it
has one, the headsets, the streaming software, and what vrturner changed
(or what went wrong).

![vrturner's window](docs/window.png)

## The window

A small window shows the runtime, the headset and the running game, and has
the four things you may want to change while playing: turning on or off,
smooth or snap, and the speed (smooth) or angle (snap). The buttons are big so
they are easy to hit with a laser pointer through WayVR's desktop view; on
SteamVR, look at your real monitor through passthrough.

Changes take effect at once and are remembered per game (by SteamVR app key,
or by OpenXR application name on WiVRn), in `~/.config/vrturner/settings.json`.
Games without their own settings use the default ones, which is what you
change while no game is running.

vrturner waits for SteamVR or WiVRn to start and reconnects if the runtime
restarts. Closing the window quits and puts the play space back; `--no-ui`
runs without a window.

### In the tray instead

`vrturner --tray` (or **Start in the Tray** in the menu entry's actions,
right-click in KDE's launcher) puts an icon in the system tray instead of the
window. Its menu has the same things: what vrturner is connected to and the
running game, **Turning** on or off, **Smooth** or **Snap**, and the speeds
or snap angles to pick from; **Quit** puts the play space back. The tooltip
sums up the current settings. It works on KDE Plasma and other desktops with
a StatusNotifier tray (GNOME needs the AppIndicator extension).

## How it turns

- Push the right stick sideways past 60% to turn; let it back under 40% to
  stop. The gap stops a thumb resting near one threshold from making the turn
  flicker on and off.
- Smooth: one fixed speed (default 90°/s), starting and stopping instantly.
  There is deliberately no speed proportional to how far you push (VR comfort
  guidance: constant velocity, no ramps).
- Snap: one step (default 45°) per push; let the stick back towards the
  centre before the next one.
- A push that is mostly forward or back doesn't start a turn.
- Pivot: your head. Both the standing and seated play spaces turn, and
  SteamVR's boundary is kept where your real room is.
- SteamVR: it never saves anything to SteamVR's configuration. It shows its
  change as a live preview (the same method OVR Advanced Settings uses), and
  puts the play space back when it exits. A recenter that changes the play
  space drops the accumulated turn, as a recenter means "forward is here now".
- WiVRn / Monado: a headless OpenXR session (no graphics) reads the stick, and
  libmonado rotates the tracking origins around your head. To every app this
  is the same as you physically turning: standing, seated and floor-level
  spaces all turn, and no "reference space changing" events are sent (apps
  read those as recenters; xrizer-edge resets the game's forward on each one).
  It updates 250 times a second while turning. On exit it takes out only its
  own net turn, so changes made by other apps (e.g. a WayVR space drag) are
  kept. With `OXR_RECENTER_STAGE` set (games' room-scale space then follows
  recenters), vrturner still measures your head against the fixed room, so
  the pivot stays your head after a recenter.

## Install

Download the package for your distribution from the
[latest release](https://github.com/Patola/vrturner/releases/latest) and
install it with the distribution's package manager, which also installs what
it needs:

| Distribution | Command |
|---|---|
| Arch Linux (AUR) | `yay -S vrturner` (or `paru -S vrturner`) |
| Arch Linux (download) | `sudo pacman -U vrturner-*-x86_64.pkg.tar.zst` |
| Debian 13 | `sudo apt install ./vrturner_*.debian13_amd64.deb` |
| Ubuntu 24.04 | `sudo apt install ./vrturner_*.ubuntu24.04_amd64.deb` |
| Ubuntu 26.04 | `sudo apt install ./vrturner_*.ubuntu26.04_amd64.deb` |
| Fedora 45 | `sudo dnf install ./vrturner-*.fc45.x86_64.rpm` |

Each package fits only the distribution and version it names. On Arch, the
AUR has [vrturner](https://aur.archlinux.org/packages/vrturner), which
installs the latest release. For the latest commit instead, build
`vrturner-git` from this tree (it fetches the source from GitHub itself):

```bash
cd packaging/arch
makepkg -si
```

Every package installs `vrturner` with a menu entry and icon. CI
(`.github/workflows/package.yml`) builds each one in a clean container of
its distribution, then installs it in another and opens the window, on
every push; a `vX.Y.Z` tag publishes a release. The Debian and Ubuntu
packages link Valve's OpenVR library statically (Debian has no OpenVR
package, Ubuntu 24.04's is old); the others use the distribution's.

## Build

Needs Rust, a C++ compiler, Qt 6 (`qt6-base` and `qt6-declarative` on Arch)
and the OpenVR SDK (`openvr` / `openvr-git` on Arch: header `openvr/openvr.h`
and `libopenvr_api.so`). The first build downloads the Rust crates, including
[CXX-Qt](https://github.com/KDAB/cxx-qt) for the window.

```bash
git clone https://github.com/Patola/vrturner
cd vrturner
cargo build --release
```

## Run

Start `vrturner` from the menu, or from a terminal (`./target/release/vrturner`
in a source build). It can be started before or after SteamVR or WiVRn.

It uses SteamVR if SteamVR is running, otherwise WiVRn (found through
`XR_RUNTIME_JSON`, the active OpenXR runtime, or WiVRn's installed manifest).
It never starts SteamVR itself.

Options: `--tray` (a tray icon instead of the window), `--no-ui` (neither),
`--log` (write a log, see below), `--speed N` (smooth speed for this run, in
degrees per second), `--backend auto|steamvr|wivrn`, `--dry-run` (read the
stick, never move the play space), `--reassert` (SteamVR: if another app's
play-space change replaces ours, show ours again). Ctrl+C quits and puts the
play space back.

The window uses Qt's Fusion style, which follows the system's light or dark
palette; set `QT_QUICK_CONTROLS_STYLE` to use another. For a picture of the
window without a display: `VRTURNER_SNAPSHOT=window.png xvfb-run -a
./target/release/vrturner`.

vrturner writes nothing to disk but your settings. Started from a terminal,
it prints what it's doing there; with `--log` it also writes it to
`~/.local/state/vrturner/run-<UTC time>.log`, which is what to attach to a
bug report. On WiVRn the log also records where the runtime puts the eyes:
whether they are canted (rotated outwards) and whether the field of view
changes while running. Both can make games look distorted.

Stick bindings: on SteamVR, defaults ship for the Steam Frame, Quest (Touch)
and Index controllers (`resources/`), and SteamVR's binding editor lists the
app while it runs. SteamVR runs inside Steam's runtime container, where
`/usr/share` is not the system's, so vrturner copies the action manifest and
bindings to `~/.local/share/vrturner/steamvr/` and hands SteamVR that copy.
On WiVRn the right thumbstick is suggested for the Frame, Quest Touch / Touch
Plus, Index and Windows MR controller profiles.

Needs, for WiVRn: the OpenXR loader (`libopenxr_loader.so.1`) and a runtime
with `XR_MND_headless` and libmonado (WiVRn and Monado have both).

## License

GPL-3.0-or-later: see [LICENSE](LICENSE). Source files carry SPDX headers.
