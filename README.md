# vrturner

Smooth or snap turning on the right stick for PC VR games that can't turn on
modern controllers, including flatscreen games modded for VR (e.g. with UEVR). It rotates the play space around your head, so the game itself is
not touched, and the game still receives the stick.

Status: **early.** Two backends: SteamVR (tested on a Steam Frame in DOOM VFR)
and WiVRn / Monado (new, not yet tested in a headset). Besides turning, both
log whether other apps change the play space, to show how they coexist with
OVR Advanced Settings and WayVR.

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
  kept.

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

Start SteamVR, or the WiVRn server with the headset connected, then:

```bash
./target/release/vrturner
```

It uses SteamVR if SteamVR is running, otherwise WiVRn (found through
`XR_RUNTIME_JSON`, the active OpenXR runtime, or WiVRn's installed manifest).
It never starts SteamVR itself.

Options: `--no-ui`, `--speed N` (smooth speed for this run, in degrees per
second), `--backend auto|steamvr|wivrn`, `--dry-run` (read the stick and log,
never move the play space), `--reassert` (SteamVR: if another app's
play-space change replaces ours, show ours again). Ctrl+C quits and puts the
play space back.

The window uses Qt's Fusion style, which follows the system's light or dark
palette; set `QT_QUICK_CONTROLS_STYLE` to use another. For a picture of the
window without a display: `VRTURNER_SNAPSHOT=window.png xvfb-run -a
./target/release/vrturner`.

Each run logs to `~/.local/state/vrturner/run-<UTC time>.log`.

Stick bindings: on SteamVR, defaults ship for the Steam Frame, Quest (Touch)
and Index controllers (`resources/`), and SteamVR's binding editor lists the
app while it runs. On WiVRn the right thumbstick is suggested for the Frame,
Quest Touch / Touch Plus, Index and Windows MR controller profiles.

Needs, for WiVRn: the OpenXR loader (`libopenxr_loader.so.1`) and a runtime
with `XR_MND_headless` and libmonado (WiVRn and Monado have both).

## License

GPL-3.0-or-later: see [LICENSE](LICENSE). Source files carry SPDX headers.
