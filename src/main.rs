// SPDX-License-Identifier: GPL-3.0-or-later
//
// vr-stickturn: turn in PC VR games that can't turn, with the right stick.
// It rotates the play space around your head; the game is not touched.
//
// Two backends: SteamVR (play-space preview through IVRChaperoneSetup) and
// WiVRn/Monado (libmonado reference-space offsets). Both log whether other
// apps change the play space, to show how they coexist with OVR Advanced
// Settings and WayVR.

mod math;
mod monado;
mod steamvr;
mod turn;

use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use math::{M34, angle_diff};
use steamvr::{SteamVr, Universe};
use turn::Dir;

static QUIT: AtomicBool = AtomicBool::new(false);

unsafe extern "C" {
    fn signal(signum: i32, handler: usize) -> usize;
}

extern "C" fn on_signal(_: i32) {
    QUIT.store(true, Ordering::SeqCst);
}

const USAGE: &str = "\
vr-stickturn: smooth turning on the right stick for VR games that can't turn

Usage: vr-stickturn [--speed DEG_PER_SEC] [--backend auto|steamvr|wivrn]
                    [--dry-run] [--reassert] [--manifest PATH]

  --speed N      turning speed in degrees per second (default 90)
  --backend B    auto (default): SteamVR if it is running, otherwise WiVRn
                 (or another Monado-based runtime)
  --dry-run      read the stick and log, but never move the play space
  --reassert     SteamVR: if another app's play-space change replaces ours,
                 show ours again
  --manifest P   SteamVR action manifest (default: resources/actions.json)

Push the right stick past 60% sideways to turn; let it back under 40% to stop.
Ctrl+C quits and puts the play space back.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Backend {
    Auto,
    SteamVr,
    Wivrn,
}

struct Args {
    speed_deg: f32,
    backend: Backend,
    dry_run: bool,
    reassert: bool,
    manifest: String,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        speed_deg: 90.0,
        backend: Backend::Auto,
        dry_run: false,
        reassert: false,
        manifest: concat!(env!("CARGO_MANIFEST_DIR"), "/resources/actions.json").into(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--speed" => {
                let v = it.next().ok_or("--speed needs a value")?;
                a.speed_deg = v.parse().map_err(|_| format!("bad --speed value: {v}"))?;
                if !(1.0..=720.0).contains(&a.speed_deg) {
                    return Err("--speed must be between 1 and 720".into());
                }
            }
            "--backend" => {
                a.backend = match it.next().as_deref() {
                    Some("auto") => Backend::Auto,
                    Some("steamvr") => Backend::SteamVr,
                    Some("wivrn") | Some("monado") => Backend::Wivrn,
                    v => return Err(format!("bad --backend value: {}", v.unwrap_or("(none)"))),
                }
            }
            "--dry-run" => a.dry_run = true,
            "--reassert" => a.reassert = true,
            "--manifest" => a.manifest = it.next().ok_or("--manifest needs a path")?,
            "-h" | "--help" => return Err(String::new()),
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(a)
}

// ---------------------------------------------------------------- logging

struct Log {
    file: Option<File>,
    path: Option<PathBuf>,
    start: Instant,
}

impl Log {
    fn open() -> Self {
        let dir = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
            .map(|d| d.join("vr-stickturn"));
        let mut log = Log { file: None, path: None, start: Instant::now() };
        if let Some(dir) = dir {
            if fs::create_dir_all(&dir).is_ok() {
                let path = dir.join(format!("run-{}.log", utc_stamp(true)));
                if let Ok(f) = File::create(&path) {
                    log.file = Some(f);
                    log.path = Some(path);
                }
            }
        }
        log
    }

    fn line(&mut self, msg: &str) {
        let t = self.start.elapsed().as_secs_f64();
        let s = format!("{} +{t:8.3}s {msg}", utc_stamp(false));
        eprintln!("{s}");
        if let Some(f) = self.file.as_mut() {
            let _ = writeln!(f, "{s}");
        }
    }
}

macro_rules! log {
    ($l:expr, $($arg:tt)*) => { $l.line(&format!($($arg)*)) };
}

/// UTC time as "2026-12-09T14:30:05Z" (or "20261209-143005" for file names).
fn utc_stamp(compact: bool) -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let (h, m, s) = (rem / 3600, rem % 3600 / 60, rem % 60);
    // civil-from-days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(mo <= 2);
    if compact {
        format!("{y:04}{mo:02}{d:02}-{h:02}{m:02}{s:02}")
    } else {
        format!("{y:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
    }
}

// ---------------------------------------------------------------- play space

/// Turns the play space by `theta` radians around the head, through our
/// working copy, and shows it. Returns the standing zero pose we wrote.
fn apply_turn(vr: &SteamVr, head_raw: [f32; 3], theta: f32) -> Option<M34> {
    let standing = vr.working_zero(false)?;
    let m = M34::yaw_about(head_raw, theta);
    let new_standing = m.mul(&standing);
    vr.set_working_zero(false, &new_standing);
    if let Some(seated) = vr.working_zero(true) {
        vr.set_working_zero(true, &m.mul(&seated));
    }
    // Keep SteamVR's boundary where the real room is: corners are stored in
    // standing space, so re-express them through the new zero pose.
    let bounds = vr.working_bounds();
    if !bounds.is_empty() {
        let to_new = new_standing.inverse_rigid().mul(&standing);
        let moved: Vec<_> = bounds.iter().map(|q| q.map(|c| to_new.apply(c))).collect();
        vr.set_working_bounds(&moved);
    }
    vr.show_preview();
    Some(new_standing)
}

/// The standing zero pose actually in effect for games, measured from the
/// headset pose in both universes: raw = Z * standing, so Z = raw * standing^-1.
fn effective_zero(vr: &SteamVr) -> Option<M34> {
    let raw = vr.hmd_pose(Universe::Raw)?;
    let standing = vr.hmd_pose(Universe::Standing)?;
    Some(raw.mul(&standing.inverse_rigid()))
}

/// (yaw difference in degrees, position difference in metres)
fn difference(a: &M34, b: &M34) -> (f32, f32) {
    let dyaw = angle_diff(a.yaw(), b.yaw()).to_degrees();
    let (ta, tb) = (a.translation(), b.translation());
    let dpos = ((ta[0] - tb[0]).powi(2) + (ta[1] - tb[1]).powi(2) + (ta[2] - tb[2]).powi(2)).sqrt();
    (dyaw, dpos)
}

fn same(d: (f32, f32)) -> bool {
    d.0.abs() < 0.5 && d.1 < 0.02
}

// ---------------------------------------------------------------- main

/// Is SteamVR's server running? Checked before connecting, because
/// connecting to SteamVR as an overlay app would start it.
fn steamvr_running() -> bool {
    let Ok(dir) = fs::read_dir("/proc") else { return false };
    dir.flatten().any(|e| {
        fs::read_to_string(e.path().join("comm")).is_ok_and(|c| c.trim_end() == "vrserver")
    })
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("{e}\n");
            }
            eprintln!("{USAGE}");
            std::process::exit(if e.is_empty() { 0 } else { 2 });
        }
    };
    unsafe {
        signal(2, on_signal as *const () as usize); // SIGINT
        signal(15, on_signal as *const () as usize); // SIGTERM
    }

    let mut log = Log::open();
    log!(log, "vr-stickturn {} starting: speed {} deg/s{}{}", env!("CARGO_PKG_VERSION"), args.speed_deg,
        if args.dry_run { ", DRY RUN (play space never moved)" } else { "" },
        if args.reassert { ", reassert on" } else { "" });
    if let Some(p) = &log.path {
        log!(log, "log file: {}", p.display());
    }

    let backend = match args.backend {
        Backend::Auto if steamvr_running() => Backend::SteamVr,
        Backend::Auto => Backend::Wivrn,
        b => b,
    };
    match backend {
        Backend::SteamVr => run_steamvr(&args, &mut log),
        _ => run_wivrn(&args, &mut log),
    }
}

fn run_steamvr(args: &Args, log: &mut Log) {
    log!(log, "backend: SteamVR");
    let vr = match SteamVr::connect(&args.manifest) {
        Ok(v) => v,
        Err(e) => {
            log!(log, "could not connect to SteamVR: {e}");
            std::process::exit(1);
        }
    };
    log!(log, "connected to SteamVR as an overlay app; manifest {}", args.manifest);
    log!(log, "scene app: {}", vr.scene_app_key().unwrap_or_else(|| "(none)".into()));

    let speed = args.speed_deg.to_radians();
    let mut dir = Dir::Idle;
    let mut session_turn = 0.0f32; // radians turned since start or last recenter
    let mut turn_start = 0.0f32;
    let mut last_written = vr.working_zero(false);
    let mut stick_was_active: Option<bool> = None;
    let mut stick_error_logged = false;
    let mut last = Instant::now();
    let mut next_check = Instant::now();
    let mut pending_reset_check: Option<Instant> = None;
    let mut mismatch_since: Option<Instant> = None;
    let mut last_status: (bool, bool) = (true, true); // (working copy ours, effective ours)
    let mut last_status_log = Instant::now();

    if let (Some(w), Some(e)) = (last_written, effective_zero(&vr)) {
        let d = difference(&e, &w);
        log!(log, "at start: effective vs our working copy: {:+.1} deg, {:.3} m{}", d.0, d.1,
            if same(d) { " (same)" } else { " (another app's play-space change is in effect)" });
    }

    while !QUIT.load(Ordering::SeqCst) {
        if vr.wait_frame(100) != 0 {
            std::thread::sleep(Duration::from_millis(11));
        }
        let now = Instant::now();
        let dt = (now - last).as_secs_f32().min(0.05);
        last = now;

        let ev = vr.poll_events();
        if ev.quit != 0 {
            log!(log, "SteamVR is quitting");
            break;
        }
        if ev.dashboard_on != 0 {
            log!(log, "dashboard opened");
        }
        if ev.dashboard_off != 0 {
            log!(log, "dashboard closed");
            next_check = now + Duration::from_millis(300);
        }
        if ev.scene_changed != 0 {
            log!(log, "scene app: {}", vr.scene_app_key().unwrap_or_else(|| "(none)".into()));
        }
        if ev.zero_reset != 0 || ev.universe_changed != 0 {
            log!(log, "SteamVR event: {}{}",
                if ev.zero_reset != 0 { "zero pose reset " } else { "" },
                if ev.universe_changed != 0 { "universe changed" } else { "" });
            pending_reset_check = Some(now + Duration::from_millis(150));
        }

        // A recenter defines a new forward: if it changed what's in effect,
        // drop our turn and start from the new play space.
        if pending_reset_check.is_some_and(|t| now >= t) {
            pending_reset_check = None;
            if let (Some(w), Some(e)) = (vr.working_zero(false), effective_zero(&vr)) {
                let d = difference(&e, &w);
                if same(d) {
                    log!(log, "  ...play space in effect is still ours; keeping our turn");
                } else {
                    log!(log, "  ...play space changed ({:+.1} deg, {:.3} m): dropping our turn of {:+.1} deg",
                        d.0, d.1, session_turn.to_degrees());
                    if !args.dry_run {
                        vr.revert();
                    }
                    session_turn = 0.0;
                    last_written = vr.working_zero(false);
                }
            }
        }

        // Stick
        match vr.read_stick() {
            Ok(s) => {
                if stick_was_active != Some(s.active) {
                    log!(log, "turn stick {}", if s.active { "active (binding found)" }
                        else { "inactive (controller off, or no binding for this controller)" });
                    stick_was_active = Some(s.active);
                }
                let new_dir = if s.active { turn::next(dir, s.x, s.y) } else { Dir::Idle };
                if new_dir != dir {
                    match new_dir {
                        Dir::Idle => log!(log, "turn stop: {:+.1} deg this turn, {:+.1} deg in total",
                            (session_turn - turn_start).to_degrees(), session_turn.to_degrees()),
                        _ => {
                            turn_start = session_turn;
                            log!(log, "turn {} (stick x {:+.2}, y {:+.2})",
                                if new_dir == Dir::Right { "right" } else { "left" }, s.x, s.y);
                        }
                    }
                    dir = new_dir;
                }
            }
            Err(code) => {
                if !stick_error_logged {
                    log!(log, "reading the stick failed: EVRInputError {code}");
                    stick_error_logged = true;
                }
                dir = Dir::Idle;
            }
        }

        if dir != Dir::Idle {
            let theta = dir.sign() * speed * dt;
            session_turn += theta;
            // What games see trails our writes by about a frame while turning;
            // only compare once the stick has been at rest for a moment.
            next_check = now + Duration::from_millis(300);
            if !args.dry_run {
                if let Some(head) = vr.hmd_pose(Universe::Raw) {
                    if let Some(w) = apply_turn(&vr, head.translation(), theta) {
                        last_written = Some(w);
                    }
                }
            }
        }

        // Coexistence monitor, 4 times a second.
        if now >= next_check {
            next_check = now + Duration::from_millis(250);
            if let (Some(w), Some(lw), Some(e)) = (vr.working_zero(false), last_written, effective_zero(&vr)) {
                let dw = difference(&w, &lw); // has someone written into our working copy?
                let de = difference(&e, &w); // is our working copy what games see?
                let status = (same(dw), same(de));
                if status != last_status || (!status.1 && now - last_status_log > Duration::from_secs(5)) {
                    log!(log, "monitor: working copy {} ({:+.1} deg, {:.3} m); in effect {} ({:+.1} deg, {:.3} m)",
                        if status.0 { "= ours" } else { "CHANGED BY ANOTHER APP" }, dw.0, dw.1,
                        if status.1 { "= our working copy" } else { "DIFFERS (another app's preview?)" }, de.0, de.1);
                    last_status = status;
                    last_status_log = now;
                }
                if !status.0 {
                    // Someone else wrote our working copy: adopt it as the new base.
                    last_written = Some(w);
                }
                if status.1 {
                    mismatch_since = None;
                } else if args.reassert && !args.dry_run && session_turn != 0.0 && pending_reset_check.is_none() {
                    let since = *mismatch_since.get_or_insert(now);
                    if now - since > Duration::from_millis(300) {
                        log!(log, "reassert: showing our play space again");
                        vr.show_preview();
                        mismatch_since = None;
                    }
                }
            }
        }
    }

    if !args.dry_run {
        vr.revert();
        log!(log, "play space put back (our turn of {:+.1} deg dropped)", session_turn.to_degrees());
    }
    log!(log, "exiting");
}

// ---------------------------------------------------------------- WiVRn / Monado

/// The tracking-origin change that turns the player by `theta` radians (positive
/// = right) around `head`, both in the runtime's root space. Rotating the
/// devices left makes the world appear to turn right, hence the minus.
fn origin_turn(head: [f32; 3], theta: f32) -> M34 {
    M34::yaw_about(head, -theta)
}

fn run_wivrn(args: &Args, log: &mut Log) {
    use monado::MonadoBackend;

    log!(log, "backend: WiVRn / Monado (turning by rotating the tracking origins)");
    let Some(json) = monado::find_runtime_json() else {
        log!(log, "no OpenXR runtime found (no XR_RUNTIME_JSON, active runtime, or installed WiVRn/Monado)");
        std::process::exit(1);
    };
    // libmonado and the OpenXR loader must talk to the same runtime.
    unsafe { std::env::set_var("XR_RUNTIME_JSON", &json) };
    log!(log, "OpenXR runtime: {}", json.display());

    let mut be = match MonadoBackend::connect() {
        Ok(b) => b,
        Err(e) => {
            log!(log, "could not connect: {e}");
            log!(log, "(is the WiVRn server running with the headset connected?)");
            std::process::exit(1);
        }
    };
    log!(log, "connected: headless OpenXR session + libmonado; stick suggested for: {}",
        be.accepted_profiles.join(", "));

    let mut last_written: Vec<(u32, M34)> = Vec::new();
    match be.origins() {
        Ok((list, failed)) => {
            for (id, name, m) in &list {
                let t = m.translation();
                log!(log, "tracking origin {id} \"{name}\": yaw {:+.1} deg, position ({:+.2}, {:+.2}, {:+.2})",
                    m.yaw().to_degrees(), t[0], t[1], t[2]);
            }
            for (id, name, why) in &failed {
                log!(log, "tracking origin {id} \"{name}\" can't be read ({why}); it will be left alone");
            }
            if list.is_empty() {
                log!(log, "no tracking origin can be moved; turning won't work");
            }
            last_written = list.into_iter().map(|(id, _, m)| (id, m)).collect();
        }
        Err(e) => log!(log, "{e}"),
    }

    let speed = args.speed_deg.to_radians();
    let mut dir = Dir::Idle;
    let mut ours = M34::IDENTITY; // our net change, applied to every origin
    let mut session_turn = 0.0f32;
    let mut turn_start = 0.0f32;
    let mut stick_was_active: Option<bool> = None;
    let mut error_logged = false;
    let mut was_focused = false;
    let mut space_events = 0u32;
    let mut last = Instant::now();
    let mut next_check = Instant::now();

    while !QUIT.load(Ordering::SeqCst) {
        let ev = match be.poll_events() {
            Ok(ev) => ev,
            Err(e) => {
                log!(log, "{e}");
                break;
            }
        };
        if let Some(s) = ev.state {
            log!(log, "session state: {s:?}");
        }
        if ev.quit {
            log!(log, "the runtime is closing the session");
            break;
        }
        if ev.profile_changed {
            log!(log, "right controller profile: {}", be.right_profile().unwrap_or_else(|| "(none)".into()));
        }
        // We no longer move reference spaces, so these come from others
        // (a recenter, a WayVR space drag).
        space_events += ev.space_changes;
        if !be.focused() {
            was_focused = false;
            dir = Dir::Idle;
            std::thread::sleep(Duration::from_millis(20));
            last = Instant::now();
            continue;
        }
        if !was_focused {
            was_focused = true;
            log!(log, "session focused; reading the stick");
        }

        let now = Instant::now();
        let dt = (now - last).as_secs_f32().min(0.05);
        last = now;

        match be.read_stick() {
            Ok(s) => {
                if stick_was_active != Some(s.active) {
                    log!(log, "turn stick {}", if s.active { "active (binding found)" }
                        else { "inactive (controller off, or no binding for this controller)" });
                    stick_was_active = Some(s.active);
                }
                let new_dir = if s.active { turn::next(dir, s.x, s.y) } else { Dir::Idle };
                if new_dir != dir {
                    match new_dir {
                        Dir::Idle => log!(log, "turn stop: {:+.1} deg this turn, {:+.1} deg in total",
                            (session_turn - turn_start).to_degrees(), session_turn.to_degrees()),
                        _ => {
                            turn_start = session_turn;
                            log!(log, "turn {} (stick x {:+.2}, y {:+.2})",
                                if new_dir == Dir::Right { "right" } else { "left" }, s.x, s.y);
                        }
                    }
                    dir = new_dir;
                }
            }
            Err(e) => {
                if !error_logged {
                    log!(log, "{e}");
                    error_logged = true;
                }
                dir = Dir::Idle;
            }
        }

        if dir == Dir::Idle {
            // Monitor, 4 times a second: did anything else move an origin
            // (e.g. a calibration tool), or a reference space?
            if now >= next_check {
                next_check = now + Duration::from_millis(250);
                if let Ok((list, _)) = be.origins() {
                    for (id, name, cur) in list {
                        let prev = last_written.iter().find(|(i, _)| *i == id).map(|(_, m)| *m);
                        if let Some(prev) = prev {
                            let d = difference(&cur, &prev);
                            if !same(d) {
                                log!(log, "tracking origin \"{name}\" moved by another app ({:+.1} deg, {:.3} m)", d.0, d.1);
                            }
                        }
                        last_written.retain(|(i, _)| *i != id);
                        last_written.push((id, cur));
                    }
                }
                if space_events > 0 {
                    log!(log, "{space_events} reference-space change event(s) from the runtime or other apps");
                    space_events = 0;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }

        // Turning. Games sample poses on their own schedule, so update often
        // (250 times a second) to keep each step small.
        let theta = dir.sign() * speed * dt;
        session_turn += theta;
        next_check = now + Duration::from_millis(300);
        if !args.dry_run {
            match be.head_root() {
                Ok(Some(head)) => {
                    let m = origin_turn(head, theta);
                    match be.transform_origins(&m) {
                        Ok(written) => {
                            ours = m.mul(&ours);
                            for (id, w) in written {
                                last_written.retain(|(i, _)| *i != id);
                                last_written.push((id, w));
                            }
                        }
                        Err(e) if !error_logged => {
                            log!(log, "{e}");
                            error_logged = true;
                        }
                        Err(_) => {}
                    }
                }
                Ok(None) => {}
                Err(e) if !error_logged => {
                    log!(log, "{e}");
                    error_logged = true;
                }
                Err(_) => {}
            }
        }
        std::thread::sleep(Duration::from_millis(4));
    }

    // Take out only our own net turn, so changes other apps made are kept.
    if !args.dry_run && ours != M34::IDENTITY {
        match be.transform_origins(&ours.inverse_rigid()) {
            Ok(_) => log!(log, "our turn taken out ({:+.1} deg net)", (-ours.yaw()).to_degrees()),
            Err(e) => log!(log, "{e}"),
        }
    }
    log!(log, "exiting");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A positive (right) turn must leave the player facing to the right of
    /// where they faced before, in every app's space.
    #[test]
    fn origin_turn_right_turns_the_player_right() {
        let head = [0.7, 1.6, -0.3];
        let m = origin_turn(head, 0.3);
        // The head stays put...
        let h = m.apply(head);
        assert!((h[0] - head[0]).abs() < 1e-5 && (h[2] - head[2]).abs() < 1e-5);
        // ...and a point straight ahead of it moves to the right (+x).
        let ahead = m.apply([head[0], head[1], head[2] - 1.0]);
        assert!(ahead[0] > head[0], "{ahead:?}");
    }
}
