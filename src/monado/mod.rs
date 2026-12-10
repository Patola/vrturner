// SPDX-License-Identifier: GPL-3.0-or-later
//
// WiVRn / Monado backend. A headless OpenXR session (XR_MND_headless) reads
// the stick: it needs no graphics, Monado treats it as always focused, and the
// game keeps receiving the same input.
//
// Turning rotates the tracking origins (libmonado), not the reference spaces.
// To every app this looks exactly like the player physically turning: every
// space (STAGE, LOCAL, LOCAL_FLOOR, per-app LOCAL) turns, and no
// reference-space-change events are sent. Those events mean "recenter" to
// apps: xrizer-edge resets the game's forward on each LOCAL change, which
// cancelled the turn step by step. Monado maps submitted frames into the
// headset's tracking space through the origin offset, so the picture lands
// where it should.

use std::path::PathBuf;

use libmonado::{ClientLogic, ClientState, Monado, Pose, ReferenceSpaceType};
use openxr as xr;

use crate::math::M34;

// The openxr crate keeps extension names with their trailing NUL, both when
// it enumerates them and when it passes them to the runtime.
const FRAME_EXT: &[u8] = b"XR_VALVE_frame_controller_interaction\0";

/// Profiles we suggest the right stick for. Ones the runtime rejects are
/// skipped; the runtime picks whichever matches the connected controllers.
const PROFILES: &[(&str, &str)] = &[
    ("/interaction_profiles/valve/frame_controller_valve", "/user/hand/right/input/thumbstick"),
    ("/interaction_profiles/meta/touch_controller_plus", "/user/hand/right/input/thumbstick"),
    ("/interaction_profiles/oculus/touch_controller", "/user/hand/right/input/thumbstick"),
    ("/interaction_profiles/valve/index_controller", "/user/hand/right/input/thumbstick"),
    ("/interaction_profiles/microsoft/motion_controller", "/user/hand/right/input/thumbstick"),
];

/// Where to find the OpenXR runtime (and with it libmonado): XR_RUNTIME_JSON,
/// else the active runtime, else WiVRn's or Monado's installed manifest.
pub fn find_runtime_json() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("XR_RUNTIME_JSON") {
        return Some(PathBuf::from(p));
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let config_home = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| home.map(|h| h.join(".config")));
    let config_dirs = std::env::var("XDG_CONFIG_DIRS").unwrap_or_else(|_| "/etc/xdg".into());
    let active = config_home
        .into_iter()
        .chain(config_dirs.split(':').filter(|d| !d.is_empty()).map(PathBuf::from))
        .map(|d| d.join("openxr/1/active_runtime.json"));
    let installed = ["/usr/share/openxr/1/openxr_wivrn.json", "/usr/share/openxr/1/openxr_monado.json"]
        .into_iter()
        .map(PathBuf::from);
    active.chain(installed).find(|p| p.exists())
}

/// Whether the runtime's server is up, judged by its IPC socket, so that we
/// don't make libmonado print connection errors every few seconds while
/// waiting. WiVRn listens on $XDG_RUNTIME_DIR/wivrn/comp_ipc, Monado on
/// $XDG_RUNTIME_DIR/monado_comp_ipc.
pub fn server_present() -> bool {
    let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) else { return true };
    dir.join("wivrn/comp_ipc").exists() || dir.join("monado_comp_ipc").exists()
}

/// The runtime's libmonado, from the manifest's MND_libmonado_path (relative
/// paths are relative to the manifest).
fn libmonado_path(json: &std::path::Path) -> Result<PathBuf, String> {
    let text = std::fs::read_to_string(json).map_err(|e| format!("reading {}: {e}", json.display()))?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("parsing {}: {e}", json.display()))?;
    let lib = v["runtime"]["MND_libmonado_path"]
        .as_str()
        .ok_or_else(|| format!("{} names no libmonado (MND_libmonado_path)", json.display()))?;
    let lib = PathBuf::from(lib);
    Ok(if lib.is_absolute() {
        lib
    } else {
        // The manifest may be a symlink (active_runtime.json): resolve it first.
        let real = std::fs::canonicalize(json).unwrap_or_else(|_| json.to_path_buf());
        real.parent().map(|d| d.join(&lib)).unwrap_or(lib)
    })
}

pub struct Stick {
    pub x: f32,
    pub y: f32,
    pub active: bool,
}

#[derive(Default)]
pub struct Events {
    pub quit: bool,
    pub state: Option<xr::SessionState>,
    pub space_changes: u32,
    pub profile_changed: bool,
}

fn pose_to_m34(p: &Pose) -> M34 {
    M34::from_pose(
        [p.orientation.v.x, p.orientation.v.y, p.orientation.v.z, p.orientation.s],
        [p.position.x, p.position.y, p.position.z],
    )
}

fn m34_to_pose(m: &M34) -> Pose {
    let q = m.quaternion();
    let t = m.translation();
    Pose {
        position: mint::Vector3 { x: t[0], y: t[1], z: t[2] },
        orientation: mint::Quaternion { v: mint::Vector3 { x: q[0], y: q[1], z: q[2] }, s: q[3] },
    }
}

/// One eye as the runtime places it relative to the head.
pub struct Eye {
    /// Where the eye looks, relative to the head's forward: degrees to the
    /// right and up, and the eye's whole rotation (including roll).
    pub right_deg: f32,
    pub up_deg: f32,
    pub total_deg: f32,
    /// Offset from the head, metres.
    pub pos: [f32; 3],
    /// Field of view, degrees: left, right, up, down edges (left and down
    /// negative).
    pub fov: [f32; 4],
}

/// Direction an eye rotated by `q` (x, y, z, w) looks, relative to the
/// head's forward (-Z, Y up): degrees right, degrees up, and the whole
/// rotation angle.
pub fn eye_angles(q: [f32; 4]) -> (f32, f32, f32) {
    let r = M34::from_pose(q, [0.0; 3]);
    // forward = R * (0, 0, -1)
    let f = [-r.m[0][2], -r.m[1][2], -r.m[2][2]];
    let right = f[0].atan2(-f[2]).to_degrees();
    let up = f[1].atan2((f[0] * f[0] + f[2] * f[2]).sqrt()).to_degrees();
    let total = (2.0 * q[3].abs().min(1.0).acos()).to_degrees();
    (right, up, total)
}

pub struct MonadoBackend {
    // Declared first so they are dropped before the session and instance.
    stick: xr::Action<xr::Vector2f>,
    set: xr::ActionSet,
    view: xr::Space,
    stage: xr::Space,
    session: xr::Session<xr::Headless>,
    instance: xr::Instance,
    _entry: xr::Entry,
    mnd: Monado,
    right: xr::Path,
    buf: xr::EventDataBuffer,
    running: bool,
    focused: bool,
    pub accepted_profiles: Vec<String>,
    /// The headset, as the runtime names it (e.g. which streamer and device).
    pub system_name: String,
    pub frame_ext: bool,
}

fn xr_err(what: &str) -> impl Fn(xr::sys::Result) -> String + '_ {
    move |e| format!("{what}: {e}")
}

impl MonadoBackend {
    /// Connects to the runtime described by the manifest `json`: libmonado
    /// from its MND_libmonado_path, OpenXR through the loader.
    pub fn connect(json: &std::path::Path) -> Result<Self, String> {
        let lib = libmonado_path(json)?;
        let mnd = Monado::create(&lib).map_err(|e| format!("libmonado ({}): {e:?}", lib.display()))?;

        let entry = unsafe { xr::Entry::load(&()) }.map_err(|e| format!("OpenXR loader: {e}"))?;
        let avail = entry.enumerate_extensions().map_err(xr_err("enumerating extensions"))?;
        if !avail.mnd_headless {
            return Err("the runtime has no XR_MND_headless".into());
        }
        if !avail.khr_convert_timespec_time {
            return Err("the runtime has no XR_KHR_convert_timespec_time".into());
        }
        let mut exts = xr::ExtensionSet::default();
        exts.mnd_headless = true;
        exts.khr_convert_timespec_time = true;
        exts.meta_touch_controller_plus = avail.meta_touch_controller_plus;
        let frame_ext = avail.other.iter().any(|e| e.as_slice() == FRAME_EXT);
        if frame_ext {
            exts.other.push(FRAME_EXT.to_vec());
        }

        let instance = entry
            .create_instance(
                &xr::ApplicationInfo {
                    application_name: "vrturner",
                    application_version: 1,
                    engine_name: "vrturner",
                    engine_version: 1,
                    api_version: xr::Version::new(1, 0, 0),
                },
                &exts,
                &[],
                &(),
            )
            .map_err(xr_err("creating the OpenXR instance"))?;
        let system = instance
            .system(xr::FormFactor::HEAD_MOUNTED_DISPLAY)
            .map_err(xr_err("finding the headset"))?;
        let system_name = instance
            .system_properties(system)
            .map(|p| p.system_name)
            .unwrap_or_else(|_| "(unknown)".into());
        let (session, _waiter, _stream) = unsafe {
            instance.create_session::<xr::Headless>(system, &xr::headless::SessionCreateInfo {})
        }
        .map_err(xr_err("creating the headless session"))?;

        let set = instance.create_action_set("turn", "Turning", 0).map_err(xr_err("action set"))?;
        let stick = set
            .create_action::<xr::Vector2f>("stick", "Turn stick (left/right)", &[])
            .map_err(xr_err("stick action"))?;
        let mut accepted_profiles = Vec::new();
        for (profile, input) in PROFILES {
            let (Ok(p), Ok(i)) = (instance.string_to_path(profile), instance.string_to_path(input)) else {
                continue;
            };
            if instance.suggest_interaction_profile_bindings(p, &[xr::Binding::new(&stick, i)]).is_ok() {
                accepted_profiles.push(profile.to_string());
            }
        }
        session.attach_action_sets(&[&set]).map_err(xr_err("attaching actions"))?;
        let right = instance.string_to_path("/user/hand/right").map_err(xr_err("path"))?;
        let view = session
            .create_reference_space(xr::ReferenceSpaceType::VIEW, xr::Posef::IDENTITY)
            .map_err(xr_err("view space"))?;
        let stage = session
            .create_reference_space(xr::ReferenceSpaceType::STAGE, xr::Posef::IDENTITY)
            .map_err(xr_err("stage space"))?;

        Ok(Self {
            stick,
            set,
            view,
            stage,
            session,
            instance,
            _entry: entry,
            mnd,
            right,
            buf: xr::EventDataBuffer::new(),
            running: false,
            focused: false,
            accepted_profiles,
            system_name,
            frame_ext,
        })
    }

    pub fn running(&self) -> bool {
        self.running
    }

    pub fn focused(&self) -> bool {
        self.focused
    }

    pub fn poll_events(&mut self) -> Result<Events, String> {
        let mut ev = Events::default();
        loop {
            let event = self.instance.poll_event(&mut self.buf).map_err(xr_err("polling events"))?;
            let Some(event) = event else { break };
            match event {
                xr::Event::SessionStateChanged(e) => {
                    let state = e.state();
                    ev.state = Some(state);
                    match state {
                        xr::SessionState::READY if !self.running => {
                            self.session
                                .begin(xr::ViewConfigurationType::PRIMARY_STEREO)
                                .map_err(xr_err("beginning the session"))?;
                            self.running = true;
                        }
                        xr::SessionState::STOPPING => {
                            let _ = self.session.end();
                            self.running = false;
                        }
                        xr::SessionState::EXITING | xr::SessionState::LOSS_PENDING => ev.quit = true,
                        _ => {}
                    }
                    self.focused = state == xr::SessionState::FOCUSED;
                }
                xr::Event::ReferenceSpaceChangePending(_) => ev.space_changes += 1,
                xr::Event::InteractionProfileChanged(_) => ev.profile_changed = true,
                xr::Event::InstanceLossPending(_) => ev.quit = true,
                _ => {}
            }
        }
        Ok(ev)
    }

    pub fn read_stick(&self) -> Result<Stick, String> {
        self.session
            .sync_actions(&[xr::ActiveActionSet::new(&self.set)])
            .map_err(xr_err("syncing actions"))?;
        let s = self.stick.state(&self.session, xr::Path::NULL).map_err(xr_err("stick state"))?;
        Ok(Stick { x: s.current_state.x, y: s.current_state.y, active: s.is_active })
    }

    pub fn right_profile(&self) -> Option<String> {
        let p = self.session.current_interaction_profile(self.right).ok()?;
        (p != xr::Path::NULL).then(|| self.instance.path_to_string(p).ok()).flatten()
    }

    fn stage_offset(&self) -> Result<M34, String> {
        self.mnd
            .get_reference_space_offset(ReferenceSpaceType::Stage)
            .map(|p| pose_to_m34(&p))
            .map_err(|e| format!("reading the STAGE offset: {e:?}"))
    }

    /// Every tracking origin we can read: (id, name, offset in the root
    /// space), plus the ones that refuse, with the reason. WiVRn has origins
    /// (e.g. an unnamed one) that libmonado can't read or move; those are
    /// skipped rather than stopping the turn.
    pub fn origins(&self) -> Result<(Vec<(u32, String, M34)>, Vec<(u32, String, String)>), String> {
        let list = self.mnd.tracking_origins().map_err(|e| format!("listing tracking origins: {e:?}"))?;
        let (mut ok, mut failed) = (Vec::new(), Vec::new());
        for o in list {
            match o.get_offset() {
                Ok(p) => ok.push((o.id, o.name.clone(), pose_to_m34(&p))),
                Err(e) => failed.push((o.id, o.name.clone(), format!("{e:?}"))),
            }
        }
        Ok((ok, failed))
    }

    /// Applies `m` (in the root space) to every tracking origin that accepts
    /// it. Returns the new offsets by origin id; origins that refuse are left
    /// alone.
    pub fn transform_origins(&self, m: &M34) -> Result<Vec<(u32, M34)>, String> {
        let list = self.mnd.tracking_origins().map_err(|e| format!("listing tracking origins: {e:?}"))?;
        let mut out = Vec::new();
        for o in list {
            let Ok(cur) = o.get_offset() else { continue };
            let new = m.mul(&pose_to_m34(&cur));
            if o.set_offset(m34_to_pose(&new)).is_ok() {
                out.push((o.id, new));
            }
        }
        if out.is_empty() {
            return Err("no tracking origin accepted the turn".into());
        }
        Ok(out)
    }

    /// The application in front (the game), as named by its OpenXR instance.
    /// Our own session and WayVR are never it.
    pub fn primary_app(&self) -> Option<String> {
        let clients = self.mnd.clients().ok()?;
        for mut c in clients {
            let Ok(name) = c.name() else { continue };
            if name == "vrturner" || name == "wayvr" {
                continue;
            }
            if c.state().is_ok_and(|s| s.contains(ClientState::ClientPrimaryApp)) {
                return Some(name);
            }
        }
        None
    }

    /// The two eyes as the runtime gives them to every app: rotation, offset
    /// and field of view, relative to the head. Needs the session running.
    pub fn eyes(&self) -> Result<Vec<Eye>, String> {
        let now = self.instance.now().map_err(xr_err("reading the time"))?;
        let (flags, views) = self
            .session
            .locate_views(xr::ViewConfigurationType::PRIMARY_STEREO, now, &self.view)
            .map_err(xr_err("locating the eyes"))?;
        if !flags.contains(xr::ViewStateFlags::ORIENTATION_VALID) {
            return Err("the runtime has no valid eye orientations yet".into());
        }
        // An idle headset can report all-zero orientations marked valid.
        let unit = |q: &xr::Quaternionf| ((q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w) - 1.0).abs() < 0.01;
        if !views.iter().all(|v| unit(&v.pose.orientation)) {
            return Err("the runtime's eye orientations aren't valid (headset idle?)".into());
        }
        Ok(views
            .iter()
            .map(|v| {
                let o = v.pose.orientation;
                let (right_deg, up_deg, total_deg) = eye_angles([o.x, o.y, o.z, o.w]);
                let p = v.pose.position;
                Eye {
                    right_deg,
                    up_deg,
                    total_deg,
                    pos: [p.x, p.y, p.z],
                    fov: [v.fov.angle_left, v.fov.angle_right, v.fov.angle_up, v.fov.angle_down].map(f32::to_degrees),
                }
            })
            .collect())
    }

    /// The headset position in the runtime's root space (what the offsets are
    /// relative to): locate it in STAGE, then apply the STAGE offset.
    pub fn head_root(&self) -> Result<Option<[f32; 3]>, String> {
        let now = self.instance.now().map_err(xr_err("reading the time"))?;
        let loc = self.view.locate(&self.stage, now).map_err(xr_err("locating the headset"))?;
        if !loc.location_flags.contains(xr::SpaceLocationFlags::POSITION_VALID) {
            return Ok(None);
        }
        let p = loc.pose.position;
        Ok(Some(self.stage_offset()?.apply([p.x, p.y, p.z])))
    }

    /// The headset pose (position and orientation) in the runtime's root
    /// space. None while it isn't tracked.
    pub fn head_pose_root(&self) -> Result<Option<M34>, String> {
        let now = self.instance.now().map_err(xr_err("reading the time"))?;
        let loc = self.view.locate(&self.stage, now).map_err(xr_err("locating the headset"))?;
        let valid = xr::SpaceLocationFlags::POSITION_VALID | xr::SpaceLocationFlags::ORIENTATION_VALID;
        if !loc.location_flags.contains(valid) {
            return Ok(None);
        }
        let (o, p) = (loc.pose.orientation, loc.pose.position);
        Ok(Some(self.stage_offset()?.mul(&M34::from_pose([o.x, o.y, o.z, o.w], [p.x, p.y, p.z]))))
    }

    /// Where a reference space sits in the root space. LOCAL and LOCAL_FLOOR
    /// move when the runtime recenters.
    pub fn space_offset(&self, ty: ReferenceSpaceType) -> Result<M34, String> {
        self.mnd
            .get_reference_space_offset(ty)
            .map(|p| pose_to_m34(&p))
            .map_err(|e| format!("reading the {ty:?} offset: {e:?}"))
    }
}

#[cfg(test)]
mod tests {
    use super::eye_angles;

    fn yaw_quat(deg: f32) -> [f32; 4] {
        // rotation about +Y (counter-clockwise seen from above = to the left)
        let h = deg.to_radians() / 2.0;
        [0.0, h.sin(), 0.0, h.cos()]
    }

    #[test]
    fn eye_angles_name_the_direction() {
        let (r, u, t) = eye_angles([0.0, 0.0, 0.0, 1.0]);
        assert!(r.abs() < 1e-4 && u.abs() < 1e-4 && t.abs() < 1e-3);
        // An eye turned 10 deg to the left (canted outwards, left eye).
        let (r, u, t) = eye_angles(yaw_quat(10.0));
        assert!((r + 10.0).abs() < 1e-3, "{r}");
        assert!(u.abs() < 1e-3 && (t - 10.0).abs() < 1e-3);
        // Pitched up 5 deg: rotation about +X.
        let h = 5f32.to_radians() / 2.0;
        let (r, u, _) = eye_angles([h.sin(), 0.0, 0.0, h.cos()]);
        assert!(r.abs() < 1e-3 && (u - 5.0).abs() < 1e-3, "{u}");
    }
}
