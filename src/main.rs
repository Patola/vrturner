// SPDX-License-Identifier: GPL-3.0-or-later
//
// vrturner: turn in PC VR games that can't turn, with the right stick.
// It rotates the play space around your head; the game is not touched.
//
// Two backends: SteamVR (play-space preview through IVRChaperoneSetup) and
// WiVRn/Monado (tracking-origin offsets through libmonado). The turner runs
// on its own thread, waiting for a VR runtime and reconnecting when one
// appears; the window (Qt/QML) runs on the main thread and talks to it only
// through the shared settings.

mod math;
mod monado;
mod settings;
mod steamvr;
mod turn;
mod ui;

use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use math::{M34, angle_diff};
use settings::{Mode, Profile};
use steamvr::{SteamVr, Universe};
use turn::Dir;

pub(crate) static QUIT: AtomicBool = AtomicBool::new(false);

/// OXR_RECENTER_STAGE was set when vrturner started (and was cleared for
/// vrturner's own process); see main().
static RECENTER_STAGE_CLEARED: AtomicBool = AtomicBool::new(false);

unsafe extern "C" {
    fn signal(signum: i32, handler: usize) -> usize;
}

extern "C" fn on_signal(_: i32) {
    QUIT.store(true, Ordering::SeqCst);
}

const USAGE: &str = "\
vrturner: smooth or snap turning on the right stick for VR games that can't turn

Usage: vrturner [--tray | --no-ui] [--log] [--speed DEG_PER_SEC]
                [--backend auto|steamvr|wivrn] [--dry-run] [--reassert]
                [--manifest PATH]

  --tray         a tray icon with a menu instead of the window (KDE Plasma
                 and other desktops with a StatusNotifier tray)
  --no-ui        no window: just turn (settings still come from the
                 settings file, ~/.config/vrturner/settings.json)
  --log          write a log of this run to
                 ~/.local/state/vrturner/run-<UTC time>.log (by default
                 nothing is written; messages only go to a terminal, if
                 vrturner was started from one)
  --speed N      smooth turning speed for this run, in degrees per second
                 (otherwise the saved setting, 90 by default)
  --backend B    auto (default): SteamVR if it is running, otherwise WiVRn
                 (or another Monado-based runtime)
  --dry-run      read the stick, but never move the play space
  --reassert     SteamVR: if another app's play-space change replaces ours,
                 show ours again
  --manifest P   SteamVR action manifest (default: $VRTURNER_DATA_DIR, the
                 installed /usr/share/vrturner, or this source tree's resources)

Push the right stick past 60% sideways to turn; let it back under 40% to stop
(in snap mode, one step per push). vrturner waits for SteamVR or WiVRn and
reconnects if the runtime restarts. Closing the window, Quit in the tray
menu, or Ctrl+C quits and puts the play space back.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Backend {
    Auto,
    SteamVr,
    Wivrn,
}

#[derive(Clone)]
struct Args {
    no_ui: bool,
    tray: bool,
    log: bool,
    speed_deg: Option<f32>,
    backend: Backend,
    dry_run: bool,
    reassert: bool,
    manifest: String,
}

/// Where the SteamVR action manifest and its default bindings are:
/// $VRTURNER_DATA_DIR, else ../share/vrturner next to the binary (installed),
/// else resources/ two levels up (a build in this source tree's
/// target/release or target/debug). Relative to the binary, so no build path
/// is baked into it.
fn default_manifest() -> String {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(d) = std::env::var_os("VRTURNER_DATA_DIR") {
        dirs.push(PathBuf::from(d));
    }
    if let Some(bin) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
        dirs.push(bin.join("../share/vrturner"));
        dirs.push(bin.join("../../resources"));
    }
    let found = dirs.iter().map(|d| d.join("actions.json")).find(|p| p.exists());
    let path = found.unwrap_or_else(|| PathBuf::from("/usr/share/vrturner/actions.json"));
    // SteamVR wants an absolute path without "..".
    fs::canonicalize(&path).unwrap_or(path).to_string_lossy().into_owned()
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        no_ui: false,
        tray: false,
        log: false,
        speed_deg: None,
        backend: Backend::Auto,
        dry_run: false,
        reassert: false,
        manifest: default_manifest(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--no-ui" => a.no_ui = true,
            "--tray" => a.tray = true,
            "--log" => a.log = true,
            "--speed" => {
                let v = it.next().ok_or("--speed needs a value")?;
                let speed: f32 = v.parse().map_err(|_| format!("bad --speed value: {v}"))?;
                if !(1.0..=720.0).contains(&speed) {
                    return Err("--speed must be between 1 and 720".into());
                }
                a.speed_deg = Some(speed);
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
    if a.no_ui && a.tray {
        return Err("--no-ui and --tray don't go together".into());
    }
    Ok(a)
}

// ---------------------------------------------------------------- logging

/// The run's messages. By default they go nowhere but a terminal, if
/// vrturner runs in one: most people don't want a utility writing a file
/// every time they use it, and a program started from the menu has its
/// output kept in the system journal. With --log they also go to
/// ~/.local/state/vrturner/run-<UTC time>.log.
struct Log {
    file: Option<File>,
    path: Option<PathBuf>,
    to_stderr: bool,
    start: Instant,
}

impl Log {
    fn open(to_file: bool) -> Self {
        use std::io::IsTerminal;
        let mut log = Log {
            file: None,
            path: None,
            to_stderr: to_file || std::io::stderr().is_terminal(),
            start: Instant::now(),
        };
        if !to_file {
            return log;
        }
        let dir = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
            .map(|d| d.join("vrturner"));
        if let Some(dir) = dir {
            if fs::create_dir_all(&dir).is_ok() {
                let path = dir.join(format!("run-{}.log", utc_stamp(true)));
                if let Ok(f) = File::create(&path) {
                    log.file = Some(f);
                    log.path = Some(path);
                }
            }
        }
        if log.file.is_none() {
            eprintln!("vrturner: --log: couldn't create the log file in ~/.local/state/vrturner");
        }
        log
    }

    fn line(&mut self, msg: &str) {
        if !self.to_stderr && self.file.is_none() {
            return;
        }
        let t = self.start.elapsed().as_secs_f64();
        let s = format!("{} +{t:8.3}s {msg}", utc_stamp(false));
        if self.to_stderr {
            eprintln!("{s}");
        }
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

// ---------------------------------------------------------------- turning step

/// The turning decision both backends make every tick: reads the settings in
/// effect, follows the stick, logs what happens, and returns the angle to
/// turn now (radians, positive = right).
struct Stepper {
    dir: Dir,
    session_turn: f32,
    turn_start: f32,
    profile: Option<Profile>,
}

impl Stepper {
    fn new() -> Self {
        Stepper { dir: Dir::Idle, session_turn: 0.0, turn_start: 0.0, profile: None }
    }

    /// `stick`: (x, y) when the stick action is active, None otherwise.
    fn tick(&mut self, log: &mut Log, stick: Option<(f32, f32)>, dt: f32) -> f32 {
        let profile = settings::state().active();
        if self.profile != Some(profile) {
            log!(log, "settings in effect: {}", profile.describe());
            self.profile = Some(profile);
        }
        let new_dir = match stick {
            Some((x, y)) if profile.enabled => turn::next(self.dir, x, y),
            _ => Dir::Idle,
        };
        let entering = new_dir != Dir::Idle && new_dir != self.dir;
        if new_dir != self.dir {
            match new_dir {
                Dir::Idle => log!(log, "turn stop: {:+.1} deg this turn, {:+.1} deg in total",
                    (self.session_turn - self.turn_start).to_degrees(), self.session_turn.to_degrees()),
                _ => {
                    self.turn_start = self.session_turn;
                    let (x, y) = stick.unwrap_or_default();
                    log!(log, "turn {} (stick x {:+.2}, y {:+.2})",
                        if new_dir == Dir::Right { "right" } else { "left" }, x, y);
                }
            }
            let turning = new_dir != Dir::Idle;
            let mut st = settings::state();
            if st.live.turning != turning {
                st.live.turning = turning;
            }
        }
        self.dir = new_dir;
        let theta = match profile.mode {
            Mode::Smooth => new_dir.sign() * profile.speed_deg.to_radians() * dt,
            // One step per push: only when a direction is entered.
            Mode::Snap if entering => new_dir.sign() * profile.snap_deg.to_radians(),
            Mode::Snap => 0.0,
        };
        self.session_turn += theta;
        theta
    }

    fn turning(&self) -> bool {
        self.dir != Dir::Idle
    }

    /// Forgets the accumulated turn (after a recenter).
    fn reset_total(&mut self) {
        self.session_turn = 0.0;
        self.turn_start = 0.0;
    }
}

fn set_live(f: impl FnOnce(&mut settings::Live)) {
    f(&mut settings::state().live);
}

fn set_game(log: &mut Log, key: Option<String>, name: String) {
    let changed = {
        let st = settings::state();
        st.live.game_key != key
    };
    if changed {
        match &key {
            Some(k) => log!(log, "game: {name} ({k})"),
            None => log!(log, "game: none"),
        }
        set_live(|l| {
            l.game_key = key;
            l.game_name = name;
        });
    }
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
    // OXR_RECENTER_STAGE makes Monado hand every app LOCAL_FLOOR when it asks
    // for the room-scale (STAGE) space, so "STAGE" then moves with each
    // recenter. vrturner measures the head against STAGE as the fixed room to
    // find the turn's pivot; with the swap, every recenter would shift the
    // pivot away from the head. Games keep the setting: only vrturner's own
    // OpenXR session ignores it. Done first, before any other thread exists.
    if std::env::var_os("OXR_RECENTER_STAGE").is_some() {
        unsafe { std::env::remove_var("OXR_RECENTER_STAGE") };
        RECENTER_STAGE_CLEARED.store(true, Ordering::SeqCst);
    }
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
    settings::state().speed_override = args.speed_deg;

    if args.no_ui {
        turner_main(&args);
        return;
    }
    // Fusion follows the system's light or dark palette on every desktop, and
    // keeps text and controls consistent where no Qt theme is configured.
    // Set before any other thread exists: the environment isn't thread-safe.
    if std::env::var_os("QT_QUICK_CONTROLS_STYLE").is_none() {
        unsafe { std::env::set_var("QT_QUICK_CONTROLS_STYLE", "Fusion") };
    }
    let turner_args = args.clone();
    let turner = std::thread::spawn(move || turner_main(&turner_args));
    let rc = unsafe { vrturner_run_ui(args.tray as i32) };
    // The window was closed, Quit was chosen in the tray menu, or Ctrl+C:
    // stop turning and put things back.
    QUIT.store(true, Ordering::SeqCst);
    let _ = turner.join();
    if rc != 0 {
        std::process::exit(rc);
    }
}

unsafe extern "C" {
    /// src/app.cpp: runs the window (or the tray icon) until it quits.
    /// Non-zero if its QML couldn't be loaded.
    fn vrturner_run_ui(tray: i32) -> i32;
}

/// Connects to a runtime, turns until its session ends, and waits for the
/// next one, until we quit.
fn turner_main(args: &Args) {
    let mut log = Log::open(args.log);
    log!(log, "vrturner {} starting{}{}{}", env!("CARGO_PKG_VERSION"),
        args.speed_deg.map(|s| format!(", smooth speed {s} deg/s for this run")).unwrap_or_default(),
        if args.dry_run { ", DRY RUN (play space never moved)" } else { "" },
        if args.reassert { ", reassert on" } else { "" });
    if let Some(p) = &log.path {
        log!(log, "log file: {}", p.display());
    }
    let mut last_wait = String::new();
    while !QUIT.load(Ordering::SeqCst) {
        let backend = match args.backend {
            Backend::Auto if steamvr_running() => Backend::SteamVr,
            Backend::Auto => Backend::Wivrn,
            b => b,
        };
        let result = match backend {
            Backend::SteamVr => run_steamvr(args, &mut log),
            _ => run_wivrn(args, &mut log),
        };
        set_live(|l| *l = settings::Live { runtime: "Waiting for SteamVR or WiVRn…".into(), ..Default::default() });
        match result {
            Ok(()) => {
                log!(log, "session over; waiting for a VR runtime");
                last_wait.clear();
            }
            Err(e) if e != last_wait => {
                log!(log, "waiting: {e}");
                last_wait = e;
            }
            Err(_) => {}
        }
        for _ in 0..30 {
            if QUIT.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    log!(log, "exiting");
}

/// SteamVR: turns until SteamVR quits. Err if it can't connect.
/// The manifest path to give SteamVR. On Linux SteamVR runs inside Steam's
/// runtime container, where the system's /usr is not /usr: a manifest in
/// /usr/share/vrturner is "file not found" to SteamVR, and with no actions
/// there is no stick. The home directory is always shared with the
/// container, so a manifest outside it is copied (with its default bindings)
/// to ~/.local/share/vrturner/steamvr/ and that copy is used.
fn manifest_for_steamvr(manifest: &str) -> Result<String, String> {
    let home = std::env::var_os("HOME").map(PathBuf::from).ok_or("HOME is not set")?;
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".local/share"));
    manifest_under_home(manifest, &home, &data)
}

fn manifest_under_home(manifest: &str, home: &std::path::Path, data: &std::path::Path) -> Result<String, String> {
    let src = PathBuf::from(manifest);
    if src.starts_with(home) {
        return Ok(manifest.to_string());
    }
    let dst_dir = data.join("vrturner/steamvr");
    fs::create_dir_all(&dst_dir).map_err(|e| format!("creating {}: {e}", dst_dir.display()))?;
    let src_dir = src.parent().ok_or("manifest has no directory")?;
    let entries = fs::read_dir(src_dir).map_err(|e| format!("reading {}: {e}", src_dir.display()))?;
    for e in entries.flatten() {
        let path = e.path();
        if path.extension().is_some_and(|x| x == "json") {
            let to = dst_dir.join(e.file_name());
            let same = fs::read(&path).ok() == fs::read(&to).ok();
            if !same {
                fs::copy(&path, &to).map_err(|err| format!("copying {}: {err}", path.display()))?;
            }
        }
    }
    let name = src.file_name().ok_or("manifest has no file name")?;
    Ok(dst_dir.join(name).to_string_lossy().into_owned())
}

fn run_steamvr(args: &Args, log: &mut Log) -> Result<(), String> {
    let manifest = manifest_for_steamvr(&args.manifest).map_err(|e| format!("SteamVR action manifest: {e}"))?;
    let vr = SteamVr::connect(&manifest).map_err(|e| format!("SteamVR ({manifest}): {e}"))?;
    log!(log, "backend: SteamVR (overlay app; manifest {manifest})");
    let headset = vr.device_summary(0);
    log!(log, "headset: {headset}");
    set_live(|l| {
        l.runtime = "SteamVR".into();
        l.connected = true;
        l.headset = headset.split(" (").next().unwrap_or("").to_string();
    });
    let steam_game = |vr: &SteamVr| -> (Option<String>, String) {
        match vr.scene_app_key() {
            Some(k) => {
                let name = vr.app_name(&k).unwrap_or_else(|| k.clone());
                (Some(k), name)
            }
            None => (None, String::new()),
        }
    };
    let (key, name) = steam_game(&vr);
    set_game(log, key, name);

    let mut step = Stepper::new();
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

    let mut steamvr_quit = false;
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
            steamvr_quit = true;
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
            let (key, name) = steam_game(&vr);
            set_game(log, key, name);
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
                        d.0, d.1, step.session_turn.to_degrees());
                    if !args.dry_run {
                        vr.revert();
                    }
                    step.reset_total();
                    last_written = vr.working_zero(false);
                }
            }
        }

        let stick = match vr.read_stick() {
            Ok(s) => {
                if stick_was_active != Some(s.active) {
                    log!(log, "turn stick {}", if s.active { "active (binding found)" }
                        else { "inactive (controller off, or no binding for this controller)" });
                    if s.active {
                        log!(log, "right controller: {}", vr.device_summary(vr.right_hand_index()));
                    }
                    stick_was_active = Some(s.active);
                }
                s.active.then_some((s.x, s.y))
            }
            Err(code) => {
                if !stick_error_logged {
                    // 3 = InvalidHandle: SteamVR doesn't know our actions,
                    // usually because it couldn't read the action manifest.
                    log!(log, "reading the stick failed: EVRInputError {code}{}",
                        if code == 3 { " (SteamVR has no actions for vrturner: it couldn't load the action manifest; see vrserver.txt for \"Error loading action manifest\")" } else { "" });
                    stick_error_logged = true;
                }
                None
            }
        };

        let theta = step.tick(log, stick, dt);
        if step.turning() {
            // What games see trails our writes by about a frame while turning;
            // only compare once the stick has been at rest for a moment.
            next_check = now + Duration::from_millis(300);
        }
        if theta != 0.0 && !args.dry_run {
            if let Some(head) = vr.hmd_pose(Universe::Raw) {
                if let Some(w) = apply_turn(&vr, head.translation(), theta) {
                    last_written = Some(w);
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
                } else if args.reassert && !args.dry_run && step.session_turn != 0.0 && pending_reset_check.is_none() {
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

    if !args.dry_run && !steamvr_quit {
        vr.revert();
        log!(log, "play space put back (our turn of {:+.1} deg dropped)", step.session_turn.to_degrees());
    } else if steamvr_quit {
        log!(log, "SteamVR quit; it drops our play-space preview itself");
    }
    Ok(())
}

// ---------------------------------------------------------------- WiVRn / Monado

/// Watches where the runtime puts the eyes, for the log: whether they are
/// canted (rotated outwards) and whether the field of view changes while
/// running. Either can make games look distorted: many games assume parallel
/// eyes, and many read the field of view once (OpenVR games through xrizer
/// ask for the projection when they start, while xrizer hands the compositor
/// the current one with every frame).
struct EyeWatch {
    first: Option<Instant>,
    next_sample: Instant,
    tries: u32,
    samples: u32,
    /// Per eye: min and max of [right, up, rotation, fov left, right, up, down].
    lo: [[f32; 7]; 2],
    hi: [[f32; 7]; 2],
    /// The spread last reported, and when the next report may come.
    reported_spread: f32,
    next_report: Instant,
}

const EYE_NAMES: [&str; 7] = ["looks right", "looks up", "rotation", "fov left", "fov right", "fov up", "fov down"];

impl EyeWatch {
    fn new() -> Self {
        let now = Instant::now();
        EyeWatch {
            first: None,
            next_sample: now,
            tries: 0,
            samples: 0,
            lo: [[f32::INFINITY; 7]; 2],
            hi: [[f32::NEG_INFINITY; 7]; 2],
            reported_spread: 0.0,
            next_report: now,
        }
    }

    fn values(e: &monado::Eye) -> [f32; 7] {
        [e.right_deg, e.up_deg, e.total_deg, e.fov[0], e.fov[1], e.fov[2], e.fov[3]]
    }

    fn add(&mut self, eyes: &[monado::Eye]) {
        for (i, e) in eyes.iter().take(2).enumerate() {
            for (k, v) in Self::values(e).into_iter().enumerate() {
                self.lo[i][k] = self.lo[i][k].min(v);
                self.hi[i][k] = self.hi[i][k].max(v);
            }
        }
        self.samples += 1;
    }

    /// The largest change of any angle, in degrees, and what it was.
    fn spread(&self) -> (f32, String) {
        let mut best = (0.0f32, String::new());
        for i in 0..2 {
            for k in 0..7 {
                let d = self.hi[i][k] - self.lo[i][k];
                if d > best.0 {
                    best = (d, format!("{} eye {}", ["left", "right"][i], EYE_NAMES[k]));
                }
            }
        }
        best
    }

    /// Samples ten times a second while the session runs; logs the first
    /// sample in full, then how much the eyes moved.
    fn tick(&mut self, log: &mut Log, be: &monado::MonadoBackend) {
        let now = Instant::now();
        if now < self.next_sample || !be.running() {
            return;
        }
        self.next_sample = now + Duration::from_millis(100);
        let eyes = match be.eyes() {
            Ok(e) => e,
            Err(e) => {
                // Not valid for the first frames; say so only if it lasts.
                self.tries += 1;
                if self.first.is_none() && self.tries == 100 {
                    log!(log, "eye geometry: {e}");
                }
                return;
            }
        };
        if self.first.is_none() {
            self.first = Some(now);
            self.next_report = now + Duration::from_secs(20);
            Self::log_first(log, &eyes);
        }
        self.add(&eyes);
        if now >= self.next_report {
            let (spread, _) = self.spread();
            if self.samples > 0 && (self.reported_spread == 0.0 || spread > self.reported_spread + 0.1) {
                self.report(log);
                self.reported_spread = spread.max(1e-6);
            }
            self.next_report = now + Duration::from_secs(120);
        }
    }

    fn log_first(log: &mut Log, eyes: &[monado::Eye]) {
        for (i, e) in eyes.iter().enumerate() {
            log!(log, "eye {}: looks {:+.2} deg right, {:+.2} deg up (rotation {:.2} deg); offset ({:+.4}, {:+.4}, {:+.4}) m; \
                       fov left {:+.2}, right {:+.2}, up {:+.2}, down {:+.2} deg",
                ["left", "right"].get(i).unwrap_or(&"?"),
                e.right_deg, e.up_deg, e.total_deg, e.pos[0], e.pos[1], e.pos[2], e.fov[0], e.fov[1], e.fov[2], e.fov[3]);
        }
        let max = eyes.iter().map(|e| e.total_deg).fold(0.0f32, f32::max);
        if max > 0.5 {
            log!(log, "eyes are CANTED (rotated up to {max:.1} deg from the head's forward). Games that assume \
                       parallel eyes can look distorted or doubled on this headset; Monado can hand a game \
                       parallel eyes with the Steam launch option: OXR_PARALLEL_VIEWS=1 %command%");
        } else {
            let quirk = std::env::var_os("OXR_PARALLEL_VIEWS").is_some();
            log!(log, "eyes are parallel{}",
                if quirk { " (OXR_PARALLEL_VIEWS is set for vrturner, so this is after Monado's parallel-views quirk)" } else { "" });
        }
    }

    /// How much the eyes moved since the first sample.
    fn report(&self, log: &mut Log) {
        let secs = self.first.map(|t| t.elapsed().as_secs()).unwrap_or(0);
        for i in 0..2 {
            let parts: Vec<String> = (0..7)
                .map(|k| format!("{} {:+.2}..{:+.2}", EYE_NAMES[k], self.lo[i][k], self.hi[i][k]))
                .collect();
            log!(log, "{} eye over {secs} s ({} samples): {}", ["left", "right"][i], self.samples, parts.join(", "));
        }
        let (spread, what) = self.spread();
        if spread > 0.2 {
            log!(log, "eye geometry CHANGES while running (up to {spread:.2} deg, {what}). Games that read the \
                       field of view once render with a stale one, and the view swims or looks distorted");
        } else {
            log!(log, "eye geometry steady (largest change {spread:.2} deg)");
        }
    }
}

/// A pose for the log: position in metres and yaw in degrees.
fn fmt_pose(m: &M34) -> String {
    let t = m.translation();
    format!("({:+.2}, {:+.2}, {:+.2}) yaw {:+.0}", t[0], t[1], t[2], m.yaw().to_degrees())
}

/// Logs where the standing (LOCAL) and room (STAGE) spaces are, and the head
/// in the root space and relative to LOCAL. A recenter moves LOCAL to the
/// head; this shows where it went.
fn log_spaces(log: &mut Log, be: &monado::MonadoBackend, why: &str) {
    use libmonado::ReferenceSpaceType as R;
    let local = be.space_offset(R::Local);
    let stage = be.space_offset(R::Stage);
    let head = be.head_pose_root();
    let f = |r: &Result<M34, String>| match r {
        Ok(m) => fmt_pose(m),
        Err(e) => e.clone(),
    };
    let head_s = match &head {
        Ok(Some(h)) => fmt_pose(h),
        Ok(None) => "not tracked".into(),
        Err(e) => e.clone(),
    };
    let in_local = match (&local, &head) {
        (Ok(l), Ok(Some(h))) => fmt_pose(&l.inverse_rigid().mul(h)),
        _ => "-".into(),
    };
    log!(log, "spaces ({why}): LOCAL at {}, STAGE at {}; head at {head_s} (in LOCAL: {in_local})", f(&local), f(&stage));
}

/// WiVRn / Monado: turns until the runtime closes our session. Err if it
/// can't connect.
fn run_wivrn(args: &Args, log: &mut Log) -> Result<(), String> {
    use monado::MonadoBackend;

    let json = monado::find_runtime_json()
        .ok_or("no OpenXR runtime found (no XR_RUNTIME_JSON, active runtime, or installed WiVRn/Monado)")?;
    if !monado::server_present() {
        return Err("SteamVR isn't running and neither is WiVRn/Monado".into());
    }
    // libmonado is loaded straight from that manifest. The OpenXR loader finds
    // the active runtime by itself; only when there is no active-runtime file
    // (rare: the server runs but nothing registered it) must it be told, and
    // then the environment has to change while the window may be reading it.
    if std::env::var_os("XR_RUNTIME_JSON").is_none() && !json.ends_with("active_runtime.json") {
        unsafe { std::env::set_var("XR_RUNTIME_JSON", &json) };
    }
    let mut be = MonadoBackend::connect(&json).map_err(|e| format!("WiVRn/Monado: {e}"))?;
    log!(log, "backend: WiVRn / Monado (turning by rotating the tracking origins); runtime {}", json.display());
    log!(log, "headset (runtime's name): {}", be.system_name);
    if RECENTER_STAGE_CLEARED.load(Ordering::SeqCst) {
        log!(log, "OXR_RECENTER_STAGE is set: games' room-scale space follows recenters; vrturner measures against the fixed room");
    }
    log!(log, "Frame controller extension: {}; stick suggested for: {}",
        if be.frame_ext { "enabled" } else { "not offered by the runtime" }, be.accepted_profiles.join(", "));
    let system_name = be.system_name.clone();
    set_live(|l| {
        l.runtime = "WiVRn".into();
        l.connected = true;
        l.headset = system_name;
    });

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

    let mut step = Stepper::new();
    let mut ours = M34::IDENTITY; // our net change, applied to every origin
    let mut stick_was_active: Option<bool> = None;
    let mut error_logged = false;
    let mut was_focused = false;
    let mut space_events = 0u32;
    let mut last = Instant::now();
    let mut next_check = Instant::now();
    let mut next_game_check = Instant::now();
    let mut session_ended = false;
    let mut eye_watch = EyeWatch::new();
    // The head's last pose in the root space, to catch it jumping (a recenter
    // that moves the tracking itself, not just the LOCAL space).
    let mut last_head: Option<(Instant, M34)> = None;
    let mut pivot_logged = false;

    while !QUIT.load(Ordering::SeqCst) {
        let ev = match be.poll_events() {
            Ok(ev) => ev,
            Err(e) => {
                log!(log, "{e}");
                session_ended = true;
                break;
            }
        };
        if let Some(s) = ev.state {
            log!(log, "session state: {s:?}");
        }
        if ev.quit {
            log!(log, "the runtime is closing the session");
            session_ended = true;
            break;
        }
        if ev.profile_changed {
            log!(log, "right controller profile: {}", be.right_profile().unwrap_or_else(|| "(none)".into()));
        }
        // We don't move reference spaces, so these come from others (a
        // recenter, a WayVR space drag).
        space_events += ev.space_changes;

        let now = Instant::now();
        if now >= next_game_check {
            next_game_check = now + Duration::from_secs(1);
            let app = be.primary_app();
            let name = app.clone().unwrap_or_default();
            set_game(log, app.map(|a| format!("openxr:{a}")), name);
        }

        eye_watch.tick(log, &be);

        if be.running() {
            if let Ok(Some(h)) = be.head_pose_root() {
                if last_head.is_none() {
                    log_spaces(log, &be, "start");
                }
                if let Some((t, prev)) = last_head {
                    let ms = (now - t).as_millis();
                    let d = h.translation().iter().zip(prev.translation()).map(|(a, b)| (a - b) * (a - b)).sum::<f32>().sqrt();
                    let dyaw = angle_diff(h.yaw(), prev.yaw()).to_degrees();
                    // Faster than a head moves: 0.3 m or 30 deg in under 0.1 s.
                    if ms < 100 && (d > 0.3 || dyaw.abs() > 30.0) {
                        log!(log, "head JUMPED {d:.2} m, {dyaw:+.0} deg in {ms} ms: from {} to {}", fmt_pose(&prev), fmt_pose(&h));
                    }
                }
                last_head = Some((now, h));
            }
        }

        if !be.focused() {
            was_focused = false;
            step.tick(log, None, 0.0);
            std::thread::sleep(Duration::from_millis(20));
            last = Instant::now();
            continue;
        }
        if !was_focused {
            was_focused = true;
            log!(log, "session focused; reading the stick");
        }

        let dt = (now - last).as_secs_f32().min(0.05);
        last = now;

        let stick = match be.read_stick() {
            Ok(s) => {
                if stick_was_active != Some(s.active) {
                    log!(log, "turn stick {}", if s.active { "active (binding found)" }
                        else { "inactive (controller off, or no binding for this controller)" });
                    stick_was_active = Some(s.active);
                }
                s.active.then_some((s.x, s.y))
            }
            Err(e) => {
                if !error_logged {
                    log!(log, "{e}");
                    error_logged = true;
                }
                None
            }
        };

        let theta = step.tick(log, stick, dt);

        if !step.turning() {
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
                    log_spaces(log, &be, "after the change");
                }
            }
        } else {
            next_check = now + Duration::from_millis(300);
        }

        if !step.turning() {
            pivot_logged = false;
        }
        if theta != 0.0 && !args.dry_run {
            match be.head_root() {
                Ok(Some(head)) => {
                    if !pivot_logged {
                        log!(log, "pivot: head at ({:+.2}, {:+.2}, {:+.2})", head[0], head[1], head[2]);
                        pivot_logged = true;
                    }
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
        // Smooth turning: update often (250 times a second), since games
        // sample poses on their own schedule. Otherwise there's no hurry.
        std::thread::sleep(Duration::from_millis(if step.turning() { 4 } else { 15 }));
    }

    if eye_watch.samples > 0 {
        eye_watch.report(log);
    }

    // Take out only our own net turn, so changes other apps made are kept.
    if !args.dry_run && ours != M34::IDENTITY {
        match be.transform_origins(&ours.inverse_rigid()) {
            Ok(_) => log!(log, "our turn taken out ({:+.1} deg net)", (-ours.yaw()).to_degrees()),
            Err(e) => log!(log, "{e}"),
        }
    }
    let _ = session_ended;
    Ok(())
}

/// The tracking-origin change that turns the player by `theta` radians (positive
/// = right) around `head`, both in the runtime's root space. Rotating the
/// devices left makes the world appear to turn right, hence the minus.
fn origin_turn(head: [f32; 3], theta: f32) -> M34 {
    M34::yaw_about(head, -theta)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet_log() -> Log {
        Log { file: None, path: None, to_stderr: false, start: Instant::now() }
    }

    /// The only test touching the shared settings, so it can't race another.
    #[test]
    fn eye_watch_finds_the_largest_change() {
        let eye = |fov_l: f32| monado::Eye { right_deg: 0.0, up_deg: 0.0, total_deg: 0.0, pos: [0.0; 3], fov: [fov_l, 40.0, 45.0, -45.0] };
        let mut w = EyeWatch::new();
        w.add(&[eye(-50.0), eye(-40.0)]);
        w.add(&[eye(-50.1), eye(-40.0)]);
        let (d, what) = w.spread();
        assert!((d - 0.1).abs() < 1e-4, "{d}");
        assert_eq!(what, "left eye fov left");
        w.add(&[eye(-50.0), eye(-41.5)]);
        let (d, what) = w.spread();
        assert!((d - 1.5).abs() < 1e-4 && what == "right eye fov left", "{d} {what}");
    }

    #[test]
    fn manifest_outside_home_is_copied_with_its_bindings() {
        let base = std::env::temp_dir().join(format!("vrturner-test-{}", std::process::id()));
        let (sys, home) = (base.join("usr/share/vrturner"), base.join("home"));
        fs::create_dir_all(&sys).unwrap();
        fs::create_dir_all(&home).unwrap();
        fs::write(sys.join("actions.json"), "{}").unwrap();
        fs::write(sys.join("bindings_x.json"), "[1]").unwrap();
        fs::write(sys.join("README"), "not json").unwrap();
        let data = home.join(".local/share");
        let got = manifest_under_home(sys.join("actions.json").to_str().unwrap(), &home, &data).unwrap();
        let dir = data.join("vrturner/steamvr");
        assert_eq!(got, dir.join("actions.json").to_str().unwrap());
        assert_eq!(fs::read_to_string(dir.join("bindings_x.json")).unwrap(), "[1]");
        assert!(!dir.join("README").exists());
        // A changed binding is refreshed; a manifest already in home is used as is.
        fs::write(sys.join("bindings_x.json"), "[2]").unwrap();
        manifest_under_home(sys.join("actions.json").to_str().unwrap(), &home, &data).unwrap();
        assert_eq!(fs::read_to_string(dir.join("bindings_x.json")).unwrap(), "[2]");
        let in_home = dir.join("actions.json").to_string_lossy().into_owned();
        assert_eq!(manifest_under_home(&in_home, &home, &data).unwrap(), in_home);
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn stepper_smooth_and_snap() {
        let mut log = quiet_log();
        let mut st = Stepper::new();
        {
            let mut s = settings::state();
            s.live.game_key = None;
            s.speed_override = None;
            s.saved.default = Profile { enabled: true, mode: Mode::Smooth, speed_deg: 90.0, snap_deg: 45.0 };
        }
        // Smooth: speed x time while held past the threshold, right is positive.
        let t = st.tick(&mut log, Some((0.9, 0.0)), 0.1);
        assert!((t - 9f32.to_radians()).abs() < 1e-5, "{t}");
        let t = st.tick(&mut log, Some((-0.9, 0.0)), 0.1);
        assert!((t + 9f32.to_radians()).abs() < 1e-5, "{t}");
        assert_eq!(st.tick(&mut log, Some((0.0, 0.0)), 0.1), 0.0);

        // Snap: one full step when a direction is entered, nothing while held.
        settings::state().saved.default.mode = Mode::Snap;
        let t = st.tick(&mut log, Some((0.9, 0.0)), 0.1);
        assert!((t - 45f32.to_radians()).abs() < 1e-5, "{t}");
        assert_eq!(st.tick(&mut log, Some((0.9, 0.0)), 0.1), 0.0);
        assert_eq!(st.tick(&mut log, Some((0.5, 0.0)), 0.1), 0.0); // still held (above 40%)
        assert_eq!(st.tick(&mut log, Some((0.2, 0.0)), 0.1), 0.0); // released
        let t = st.tick(&mut log, Some((-0.9, 0.0)), 0.1);
        assert!((t + 45f32.to_radians()).abs() < 1e-5, "{t}");

        // Off: the stick does nothing.
        settings::state().saved.default.enabled = false;
        assert_eq!(st.tick(&mut log, Some((0.2, 0.0)), 0.1), 0.0);
        assert_eq!(st.tick(&mut log, Some((0.9, 0.0)), 0.1), 0.0);
        assert!(!st.turning());
    }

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
