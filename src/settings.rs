// SPDX-License-Identifier: GPL-3.0-or-later
//
// Settings shared by the turner thread and the window: one profile for games
// without their own, plus one per game, saved to
// ~/.config/vrturner/settings.json whenever they change.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Smooth,
    Snap,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub enabled: bool,
    pub mode: Mode,
    /// Smooth turning, degrees per second.
    pub speed_deg: f32,
    /// Snap turning, degrees per flick.
    pub snap_deg: f32,
}

impl Default for Profile {
    fn default() -> Self {
        Profile { enabled: true, mode: Mode::Smooth, speed_deg: 90.0, snap_deg: 45.0 }
    }
}

/// The values the window's −/+ buttons step through.
pub const SPEEDS: [f32; 10] = [30.0, 45.0, 60.0, 90.0, 120.0, 150.0, 180.0, 240.0, 300.0, 360.0];
pub const SNAPS: [f32; 6] = [15.0, 22.5, 30.0, 45.0, 60.0, 90.0];

/// Next preset above (`up`) or below the current value; stays at the ends.
pub fn step_preset(presets: &[f32], current: f32, up: bool) -> f32 {
    if up {
        presets.iter().copied().find(|&p| p > current + 0.01).unwrap_or(presets[presets.len() - 1])
    } else {
        presets.iter().rev().copied().find(|&p| p < current - 0.01).unwrap_or(presets[0])
    }
}

impl Profile {
    pub fn describe(&self) -> String {
        let state = if self.enabled { "on" } else { "off" };
        match self.mode {
            Mode::Smooth => format!("{state}, smooth {}°/s", fmt_deg(self.speed_deg)),
            Mode::Snap => format!("{state}, snap {}°", fmt_deg(self.snap_deg)),
        }
    }
}

pub fn fmt_deg(v: f32) -> String {
    if (v - v.round()).abs() < 0.01 { format!("{}", v.round() as i32) } else { format!("{v:.1}") }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GameEntry {
    pub name: String,
    #[serde(flatten)]
    pub profile: Profile,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    /// For games without their own settings.
    pub default: Profile,
    /// By game key: "steam.app.650000" on SteamVR, "openxr:<app name>" on WiVRn.
    pub games: BTreeMap<String, GameEntry>,
}

/// What the turner is doing right now, for the window.
#[derive(Clone, Debug, Default)]
pub struct Live {
    pub runtime: String,
    pub connected: bool,
    pub headset: String,
    pub game_key: Option<String>,
    pub game_name: String,
    pub turning: bool,
}

pub struct State {
    pub saved: Saved,
    pub live: Live,
    /// `--speed` given on the command line: smooth speed for this run, until
    /// the window changes it.
    pub speed_override: Option<f32>,
    path: Option<PathBuf>,
}

fn settings_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("vrturner").join("settings.json"))
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();

/// The shared state, loaded from disk on first use.
pub fn state() -> MutexGuard<'static, State> {
    STATE
        .get_or_init(|| {
            let path = settings_path();
            let saved = path
                .as_ref()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            Mutex::new(State { saved, live: Live::default(), speed_override: None, path })
        })
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

impl State {
    /// The settings in effect: the running game's own, else the default.
    pub fn active(&self) -> Profile {
        let mut p = self
            .live
            .game_key
            .as_ref()
            .and_then(|k| self.saved.games.get(k))
            .map(|g| g.profile)
            .unwrap_or(self.saved.default);
        if let Some(s) = self.speed_override {
            p.speed_deg = s;
        }
        p
    }

    /// Whether the running game has settings of its own.
    pub fn game_has_own(&self) -> bool {
        self.live.game_key.as_ref().is_some_and(|k| self.saved.games.contains_key(k))
    }

    /// Changes the settings in effect: the running game's (created from the
    /// current values on first change), or the default when no game runs.
    /// Saves them.
    pub fn update_active(&mut self, f: impl FnOnce(&mut Profile)) {
        let current = self.active();
        self.speed_override = None;
        let profile = match self.live.game_key.clone() {
            Some(key) => {
                let name = self.live.game_name.clone();
                &mut self
                    .saved
                    .games
                    .entry(key)
                    .or_insert(GameEntry { name, profile: current })
                    .profile
            }
            None => &mut self.saved.default,
        };
        f(profile);
        self.save();
    }

    pub fn save(&self) {
        let Some(path) = &self.path else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(&self.saved) {
            // Write then rename, so a crash never leaves half a file.
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(&tmp, path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_through_presets_and_stops_at_the_ends() {
        assert_eq!(step_preset(&SPEEDS, 90.0, true), 120.0);
        assert_eq!(step_preset(&SPEEDS, 90.0, false), 60.0);
        assert_eq!(step_preset(&SPEEDS, 360.0, true), 360.0);
        assert_eq!(step_preset(&SPEEDS, 30.0, false), 30.0);
        // A value between presets goes to the nearest one in that direction.
        assert_eq!(step_preset(&SPEEDS, 100.0, true), 120.0);
        assert_eq!(step_preset(&SPEEDS, 100.0, false), 90.0);
        assert_eq!(step_preset(&SNAPS, 22.5, true), 30.0);
    }

    #[test]
    fn game_settings_start_from_what_was_in_effect() {
        let mut st = State { saved: Saved::default(), live: Live::default(), speed_override: None, path: None };
        st.saved.default.speed_deg = 120.0;
        st.live.game_key = Some("steam.app.650000".into());
        st.live.game_name = "DOOM VFR".into();
        assert!(!st.game_has_own());
        st.update_active(|p| p.mode = Mode::Snap);
        let g = &st.saved.games["steam.app.650000"];
        assert_eq!(g.name, "DOOM VFR");
        assert_eq!(g.profile.mode, Mode::Snap);
        assert_eq!(g.profile.speed_deg, 120.0);
        assert_eq!(st.saved.default.mode, Mode::Smooth);
    }

    #[test]
    fn profile_round_trips_through_json() {
        let mut saved = Saved::default();
        saved.games.insert("openxr:Foo".into(), GameEntry {
            name: "Foo".into(),
            profile: Profile { enabled: false, mode: Mode::Snap, speed_deg: 60.0, snap_deg: 30.0 },
        });
        let text = serde_json::to_string(&saved).unwrap();
        let back: Saved = serde_json::from_str(&text).unwrap();
        assert_eq!(back.games["openxr:Foo"].profile, saved.games["openxr:Foo"].profile);
    }
}
