# vr-stickturn

Smooth turning on the right stick for PC VR games that can't turn on modern
controllers. It rotates the play space around your head, so the game itself is
not touched, and the game still receives the stick.

Status: **first version, SteamVR only, used as a probe.** Besides turning, it
logs whether its play-space changes are the ones in effect, to show how it
coexists with OVR Advanced Settings and WayVR. A WiVRn/Monado backend comes
next.

## How it turns

- Push the right stick sideways past 60% to turn; let it back under 40% to
  stop. The gap stops a thumb resting near one threshold from making the turn
  flicker on and off.
- The turn runs at one fixed speed (default 90°/s), starting and stopping
  instantly. There is deliberately no speed proportional to how far you push
  (VR comfort guidance: constant velocity, no ramps).
- A push that is mostly forward or back doesn't start a turn.
- Pivot: your head. Both the standing and seated play spaces turn, and
  SteamVR's boundary is kept where your real room is.
- It never saves anything to SteamVR's configuration. It shows its change as a
  live preview (the same method OVR Advanced Settings uses), and puts the play
  space back when it exits.
- A SteamVR recenter that changes the play space drops the accumulated turn,
  as a recenter means "forward is here now".

## Build

Needs Rust and the OpenVR SDK (`openvr` / `openvr-git` on Arch: header
`openvr/openvr.h` and `libopenvr_api.so`).

```bash
cargo build --release
```

## Run

Start SteamVR first, then:

```bash
./target/release/vr-stickturn
```

Options: `--speed N` (degrees per second), `--dry-run` (read the stick and log,
never move the play space), `--reassert` (if another app's play-space change
replaces ours, show ours again). Ctrl+C quits and puts the play space back.

Each run logs to `~/.local/state/vr-stickturn/run-<UTC time>.log`.

Default stick bindings ship for the Steam Frame, Quest (Touch) and Index
controllers (`resources/`). SteamVR's binding editor lists the app while it
runs.

## License

GPL-3.0-or-later.
