// SPDX-License-Identifier: GPL-3.0-or-later
//
// Fixed-speed turning with hysteresis. The stick only switches turning on or
// off: there is no speed proportional to deflection (Patola's call, backed by
// VR comfort guidance: constant velocity, instant start and stop).

/// Stick deflection (0..1) past which turning starts.
pub const START: f32 = 0.6;
/// Deflection below which turning stops. Lower than START so a thumb resting
/// near the threshold can't make the turn flicker on and off.
pub const STOP: f32 = 0.4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Idle,
    Left,
    Right,
}

impl Dir {
    /// +1 for right, -1 for left, 0 when idle.
    pub fn sign(self) -> f32 {
        match self {
            Dir::Idle => 0.0,
            Dir::Left => -1.0,
            Dir::Right => 1.0,
        }
    }
}

/// Next turning state from the stick position. A turn only starts when the
/// push is mostly sideways, so pushing forward-ish for the game's own use of
/// the stick doesn't turn you.
pub fn next(dir: Dir, x: f32, y: f32) -> Dir {
    let sideways = x.abs() > y.abs();
    let start = |x: f32| {
        if x >= START && sideways {
            Dir::Right
        } else if x <= -START && sideways {
            Dir::Left
        } else {
            Dir::Idle
        }
    };
    match dir {
        Dir::Idle => start(x),
        Dir::Right if x < STOP => start(x),
        Dir::Left if x > -STOP => start(x),
        held => held,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_only_past_the_start_threshold() {
        assert_eq!(next(Dir::Idle, 0.55, 0.0), Dir::Idle);
        assert_eq!(next(Dir::Idle, 0.65, 0.0), Dir::Right);
        assert_eq!(next(Dir::Idle, -0.65, 0.0), Dir::Left);
    }

    #[test]
    fn keeps_turning_between_the_thresholds() {
        assert_eq!(next(Dir::Right, 0.45, 0.0), Dir::Right);
        assert_eq!(next(Dir::Left, -0.45, 0.0), Dir::Left);
    }

    #[test]
    fn stops_below_the_stop_threshold() {
        assert_eq!(next(Dir::Right, 0.35, 0.0), Dir::Idle);
        assert_eq!(next(Dir::Left, -0.35, 0.0), Dir::Idle);
    }

    #[test]
    fn flipping_the_stick_switches_direction() {
        assert_eq!(next(Dir::Right, -0.8, 0.0), Dir::Left);
        assert_eq!(next(Dir::Left, 0.8, 0.0), Dir::Right);
    }

    #[test]
    fn mostly_forward_push_does_not_start_a_turn() {
        assert_eq!(next(Dir::Idle, 0.65, 0.9), Dir::Idle);
    }
}
