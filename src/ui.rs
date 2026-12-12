// SPDX-License-Identifier: GPL-3.0-or-later
//
// The window's (and the tray menu's) view of the turner: a QObject that QML
// polls a few times a second (refresh) and calls on button presses or menu
// choices. It only reads and changes the shared settings; the turner thread
// picks changes up on its next tick.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, status)]
        #[qproperty(QString, game)]
        #[qproperty(bool, connected)]
        #[qproperty(bool, enabled)]
        #[qproperty(bool, snap)]
        #[qproperty(QString, value)]
        #[qproperty(bool, turning)]
        #[qproperty(bool, quitting)]
        /// The speeds (smooth) or snap angles (snap) to choose from, as text,
        /// and which of them is in effect (-1: a value between them).
        #[qproperty(QStringList, presets)]
        #[qproperty(i32, preset_index, cxx_name = "presetIndex")]
        /// Developer aid: VRTURNER_SNAPSHOT=file.png saves a picture of the
        /// window and quits.
        #[qproperty(QString, snapshot)]
        type TurnerUi = super::TurnerUiRust;
    }

    extern "RustQt" {
        /// Pulls the current state from the turner.
        #[qinvokable]
        fn refresh(self: Pin<&mut TurnerUi>);

        /// Turning on/off for the running game (or the default).
        #[qinvokable]
        fn toggle(self: Pin<&mut TurnerUi>);

        /// Smooth (false) or snap (true).
        #[qinvokable]
        fn choose(self: Pin<&mut TurnerUi>, snap: bool);

        /// Next (+1) or previous (-1) speed or snap angle.
        #[qinvokable]
        fn step(self: Pin<&mut TurnerUi>, delta: i32);

        /// One of `presets`, by index.
        #[qinvokable]
        #[cxx_name = "choosePreset"]
        fn choose_preset(self: Pin<&mut TurnerUi>, index: i32);
    }
}

use core::pin::Pin;
use std::sync::atomic::Ordering;

use cxx_qt_lib::{QString, QStringList};

use crate::settings::{self, Mode};

#[derive(Default)]
pub struct TurnerUiRust {
    status: QString,
    game: QString,
    connected: bool,
    enabled: bool,
    snap: bool,
    value: QString,
    turning: bool,
    quitting: bool,
    snapshot: QString,
    presets: QStringList,
    preset_index: i32,
}

impl qobject::TurnerUi {
    pub fn refresh(mut self: Pin<&mut Self>) {
        let (p, live, own) = {
            let st = settings::state();
            (st.active(), st.live.clone(), st.game_has_own())
        };
        let status = if live.connected {
            if live.headset.is_empty() { live.runtime.clone() } else { format!("{} · {}", live.runtime, live.headset) }
        } else if live.runtime.is_empty() {
            "Waiting for SteamVR or WiVRn…".to_string()
        } else {
            live.runtime.clone()
        };
        let game = match &live.game_key {
            Some(_) => format!("{}{}", live.game_name, if own { "" } else { " (default settings)" }),
            None => "No game running · default settings".to_string(),
        };
        let value = match p.mode {
            Mode::Smooth => format!("{}°/s", settings::fmt_deg(p.speed_deg)),
            Mode::Snap => format!("{}°", settings::fmt_deg(p.snap_deg)),
        };

        // Only touch properties that changed, so QML isn't redrawn 5 times a second.
        let status = QString::from(status.as_str());
        if self.status() != &status {
            self.as_mut().set_status(status);
        }
        let game = QString::from(game.as_str());
        if self.game() != &game {
            self.as_mut().set_game(game);
        }
        let value = QString::from(value.as_str());
        if self.value() != &value {
            self.as_mut().set_value(value);
        }
        let (list, current, unit) = match p.mode {
            Mode::Smooth => (&settings::SPEEDS[..], p.speed_deg, "°/s"),
            Mode::Snap => (&settings::SNAPS[..], p.snap_deg, "°"),
        };
        let presets: QStringList =
            list.iter().map(|v| QString::from(format!("{}{unit}", settings::fmt_deg(*v)).as_str())).collect();
        if self.presets() != &presets {
            self.as_mut().set_presets(presets);
        }
        let index = list.iter().position(|v| (v - current).abs() < 0.01).map_or(-1, |i| i as i32);
        if *self.preset_index() != index {
            self.as_mut().set_preset_index(index);
        }
        if *self.connected() != live.connected {
            self.as_mut().set_connected(live.connected);
        }
        if *self.enabled() != p.enabled {
            self.as_mut().set_enabled(p.enabled);
        }
        let snap = p.mode == Mode::Snap;
        if *self.snap() != snap {
            self.as_mut().set_snap(snap);
        }
        if *self.turning() != live.turning {
            self.as_mut().set_turning(live.turning);
        }
        if self.snapshot().is_empty() {
            if let Ok(path) = std::env::var("VRTURNER_SNAPSHOT") {
                self.as_mut().set_snapshot(QString::from(path.as_str()));
            }
        }
        let quitting = crate::QUIT.load(Ordering::SeqCst);
        if *self.quitting() != quitting {
            self.as_mut().set_quitting(quitting);
        }
    }

    pub fn toggle(self: Pin<&mut Self>) {
        settings::state().update_active(|p| p.enabled = !p.enabled);
        self.refresh();
    }

    pub fn choose(self: Pin<&mut Self>, snap: bool) {
        settings::state().update_active(|p| p.mode = if snap { Mode::Snap } else { Mode::Smooth });
        self.refresh();
    }

    pub fn choose_preset(self: Pin<&mut Self>, index: i32) {
        let Ok(i) = usize::try_from(index) else { return };
        settings::state().update_active(|p| match p.mode {
            Mode::Smooth => {
                if let Some(v) = settings::SPEEDS.get(i) {
                    p.speed_deg = *v;
                }
            }
            Mode::Snap => {
                if let Some(v) = settings::SNAPS.get(i) {
                    p.snap_deg = *v;
                }
            }
        });
        self.refresh();
    }

    pub fn step(self: Pin<&mut Self>, delta: i32) {
        let up = delta > 0;
        settings::state().update_active(|p| match p.mode {
            Mode::Smooth => p.speed_deg = settings::step_preset(&settings::SPEEDS, p.speed_deg, up),
            Mode::Snap => p.snap_deg = settings::step_preset(&settings::SNAPS, p.snap_deg, up),
        });
        self.refresh();
    }
}
