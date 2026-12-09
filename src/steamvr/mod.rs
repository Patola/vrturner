// SPDX-License-Identifier: GPL-3.0-or-later
//
// SteamVR backend: safe wrappers around src/steamvr/shim.cpp.

use std::ffi::{CStr, CString, c_char};

use crate::math::M34;

#[repr(C)]
#[derive(Default, Debug, Clone, Copy)]
pub struct Events {
    pub quit: i32,
    pub zero_reset: i32,
    pub universe_changed: i32,
    pub dashboard_on: i32,
    pub dashboard_off: i32,
    pub scene_changed: i32,
}

unsafe extern "C" {
    fn svr_init(manifest_path: *const c_char, err: *mut c_char, errlen: i32) -> i32;
    fn svr_shutdown();
    fn svr_wait_frame(timeout_ms: u32) -> i32;
    fn svr_poll_events(ev: *mut Events);
    fn svr_read_stick(x: *mut f32, y: *mut f32, active: *mut i32) -> i32;
    fn svr_hmd_pose(universe: i32, out12: *mut f32) -> i32;
    fn svr_get_working_zero(seated: i32, out12: *mut f32) -> i32;
    fn svr_set_working_zero(seated: i32, in12: *const f32);
    fn svr_get_working_bounds(out: *mut f32, max_quads: u32) -> u32;
    fn svr_set_working_bounds(input: *const f32, count: u32);
    fn svr_show_preview();
    fn svr_revert();
    fn svr_scene_app_key(buf: *mut c_char, len: i32) -> i32;
    fn svr_device_summary(device: u32, buf: *mut c_char, len: i32);
    fn svr_right_hand_index() -> u32;
    fn svr_app_name(app_key: *const c_char, buf: *mut c_char, len: i32);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Universe {
    #[allow(dead_code)]
    Seated = 0,
    Standing = 1,
    Raw = 2,
}

pub struct Stick {
    pub x: f32,
    pub y: f32,
    pub active: bool,
}

/// A live connection to SteamVR as an overlay application. Dropping it shuts
/// the connection down (it does not revert the play space; call `revert`).
pub struct SteamVr {
    _private: (),
}

impl SteamVr {
    pub fn connect(manifest_path: &str) -> Result<Self, String> {
        let path = CString::new(manifest_path).map_err(|e| e.to_string())?;
        let mut err = [0 as c_char; 256];
        let rc = unsafe { svr_init(path.as_ptr(), err.as_mut_ptr(), err.len() as i32) };
        if rc != 0 {
            let msg = unsafe { CStr::from_ptr(err.as_ptr()) }.to_string_lossy().into_owned();
            return Err(format!("{msg} (code {rc})"));
        }
        Ok(Self { _private: () })
    }

    pub fn wait_frame(&self, timeout_ms: u32) -> i32 {
        unsafe { svr_wait_frame(timeout_ms) }
    }

    pub fn poll_events(&self) -> Events {
        let mut ev = Events::default();
        unsafe { svr_poll_events(&mut ev) };
        ev
    }

    pub fn read_stick(&self) -> Result<Stick, i32> {
        let (mut x, mut y, mut active) = (0.0f32, 0.0f32, 0i32);
        let rc = unsafe { svr_read_stick(&mut x, &mut y, &mut active) };
        if rc != 0 {
            return Err(rc);
        }
        Ok(Stick { x, y, active: active != 0 })
    }

    pub fn hmd_pose(&self, universe: Universe) -> Option<M34> {
        let mut m = [0.0f32; 12];
        (unsafe { svr_hmd_pose(universe as i32, m.as_mut_ptr()) } != 0).then(|| M34::from_flat(&m))
    }

    pub fn working_zero(&self, seated: bool) -> Option<M34> {
        let mut m = [0.0f32; 12];
        (unsafe { svr_get_working_zero(seated as i32, m.as_mut_ptr()) } != 0).then(|| M34::from_flat(&m))
    }

    pub fn set_working_zero(&self, seated: bool, m: &M34) {
        let flat = m.to_flat();
        unsafe { svr_set_working_zero(seated as i32, flat.as_ptr()) };
    }

    /// Collision-bound quads of the working copy, as corners in standing space.
    pub fn working_bounds(&self) -> Vec<[[f32; 3]; 4]> {
        let count = unsafe { svr_get_working_bounds(std::ptr::null_mut(), 0) };
        if count == 0 {
            return Vec::new();
        }
        let mut flat = vec![0.0f32; count as usize * 12];
        let got = unsafe { svr_get_working_bounds(flat.as_mut_ptr(), count) };
        let n = got.min(count) as usize;
        (0..n)
            .map(|q| {
                let mut quad = [[0.0f32; 3]; 4];
                for (c, corner) in quad.iter_mut().enumerate() {
                    corner.copy_from_slice(&flat[q * 12 + c * 3..q * 12 + c * 3 + 3]);
                }
                quad
            })
            .collect()
    }

    pub fn set_working_bounds(&self, quads: &[[[f32; 3]; 4]]) {
        let flat: Vec<f32> = quads.iter().flatten().flatten().copied().collect();
        unsafe { svr_set_working_bounds(flat.as_ptr(), quads.len() as u32) };
    }

    pub fn show_preview(&self) {
        unsafe { svr_show_preview() };
    }

    pub fn revert(&self) {
        unsafe { svr_revert() };
    }

    /// "model (controller type, manufacturer)" of a tracked device; 0 is the headset.
    pub fn device_summary(&self, device: u32) -> String {
        let mut buf = [0 as c_char; 256];
        unsafe { svr_device_summary(device, buf.as_mut_ptr(), buf.len() as i32) };
        unsafe { CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().into_owned()
    }

    pub fn right_hand_index(&self) -> u32 {
        unsafe { svr_right_hand_index() }
    }

    /// An application's display name, if SteamVR knows it.
    pub fn app_name(&self, app_key: &str) -> Option<String> {
        let key = CString::new(app_key).ok()?;
        let mut buf = [0 as c_char; 256];
        unsafe { svr_app_name(key.as_ptr(), buf.as_mut_ptr(), buf.len() as i32) };
        let name = unsafe { CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().into_owned();
        (!name.is_empty()).then_some(name)
    }

    pub fn scene_app_key(&self) -> Option<String> {
        let mut buf = [0 as c_char; 256];
        let ok = unsafe { svr_scene_app_key(buf.as_mut_ptr(), buf.len() as i32) } != 0;
        ok.then(|| unsafe { CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().into_owned())
    }
}

impl Drop for SteamVr {
    fn drop(&mut self) {
        unsafe { svr_shutdown() };
    }
}
