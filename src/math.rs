// SPDX-License-Identifier: GPL-3.0-or-later
//
// Rigid 3x4 transforms in OpenVR's convention: row-major, +Y up, -Z forward,
// +X right. A point p maps to R*p + t.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct M34 {
    pub m: [[f32; 4]; 3],
}

impl M34 {
    pub const IDENTITY: M34 = M34 { m: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]] };

    pub fn from_flat(f: &[f32; 12]) -> Self {
        let mut m = [[0.0; 4]; 3];
        for (r, row) in m.iter_mut().enumerate() {
            row.copy_from_slice(&f[r * 4..r * 4 + 4]);
        }
        M34 { m }
    }

    pub fn to_flat(&self) -> [f32; 12] {
        let mut f = [0.0; 12];
        for r in 0..3 {
            f[r * 4..r * 4 + 4].copy_from_slice(&self.m[r]);
        }
        f
    }

    pub fn translation(&self) -> [f32; 3] {
        [self.m[0][3], self.m[1][3], self.m[2][3]]
    }

    /// self * other (apply `other` first).
    pub fn mul(&self, o: &M34) -> M34 {
        let a = &self.m;
        let b = &o.m;
        let mut r = [[0.0f32; 4]; 3];
        for i in 0..3 {
            for j in 0..4 {
                let mut s = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
                if j == 3 {
                    s += a[i][3];
                }
                r[i][j] = s;
            }
        }
        M34 { m: r }
    }

    /// Inverse of a rigid transform (rotation + translation).
    pub fn inverse_rigid(&self) -> M34 {
        let a = &self.m;
        let mut r = [[0.0f32; 4]; 3];
        for i in 0..3 {
            for j in 0..3 {
                r[i][j] = a[j][i];
            }
        }
        for i in 0..3 {
            r[i][3] = -(r[i][0] * a[0][3] + r[i][1] * a[1][3] + r[i][2] * a[2][3]);
        }
        M34 { m: r }
    }

    pub fn apply(&self, p: [f32; 3]) -> [f32; 3] {
        let a = &self.m;
        [
            a[0][0] * p[0] + a[0][1] * p[1] + a[0][2] * p[2] + a[0][3],
            a[1][0] * p[0] + a[1][1] * p[1] + a[1][2] * p[2] + a[1][3],
            a[2][0] * p[0] + a[2][1] * p[1] + a[2][2] * p[2] + a[2][3],
        ]
    }

    /// Heading of the rotation part around +Y, in radians.
    pub fn yaw(&self) -> f32 {
        self.m[0][2].atan2(self.m[2][2])
    }

    /// Rotation by `theta` radians about the vertical line through `pivot`
    /// (only pivot x and z matter).
    pub fn yaw_about(pivot: [f32; 3], theta: f32) -> M34 {
        let (s, c) = theta.sin_cos();
        let (px, pz) = (pivot[0], pivot[2]);
        // T(p) * Ry * T(-p)
        M34 {
            m: [
                [c, 0.0, s, px - (c * px + s * pz)],
                [0.0, 1.0, 0.0, 0.0],
                [-s, 0.0, c, pz - (-s * px + c * pz)],
            ],
        }
    }
}

impl M34 {
    /// From a pose: unit quaternion (x, y, z, w) and position.
    pub fn from_pose(q: [f32; 4], p: [f32; 3]) -> M34 {
        let [x, y, z, w] = q;
        M34 {
            m: [
                [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w), p[0]],
                [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w), p[1]],
                [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y), p[2]],
            ],
        }
    }

    /// Rotation part as a unit quaternion (x, y, z, w).
    pub fn quaternion(&self) -> [f32; 4] {
        let m = &self.m;
        let trace = m[0][0] + m[1][1] + m[2][2];
        let q = if trace > 0.0 {
            let s = (trace + 1.0).sqrt() * 2.0;
            [(m[2][1] - m[1][2]) / s, (m[0][2] - m[2][0]) / s, (m[1][0] - m[0][1]) / s, 0.25 * s]
        } else if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
            let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
            [0.25 * s, (m[0][1] + m[1][0]) / s, (m[0][2] + m[2][0]) / s, (m[2][1] - m[1][2]) / s]
        } else if m[1][1] > m[2][2] {
            let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
            [(m[0][1] + m[1][0]) / s, 0.25 * s, (m[1][2] + m[2][1]) / s, (m[0][2] - m[2][0]) / s]
        } else {
            let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
            [(m[0][2] + m[2][0]) / s, (m[1][2] + m[2][1]) / s, 0.25 * s, (m[1][0] - m[0][1]) / s]
        };
        let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        [q[0] / n, q[1] / n, q[2] / n, q[3] / n]
    }
}

/// Smallest signed difference between two angles, in radians.
pub fn angle_diff(a: f32, b: f32) -> f32 {
    let mut d = a - b;
    while d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    }
    while d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5)
    }

    #[test]
    fn yaw_about_keeps_the_pivot_fixed() {
        let pivot = [1.5, 1.7, -2.0];
        let m = M34::yaw_about(pivot, 0.7);
        assert!(close(m.apply(pivot), pivot));
    }

    #[test]
    fn inverse_undoes_transform() {
        let m = M34::yaw_about([0.3, 0.0, 0.9], 1.1).mul(&M34::yaw_about([-2.0, 0.0, 1.0], -0.4));
        let p = [0.2, 1.6, -0.5];
        assert!(close(m.inverse_rigid().apply(m.apply(p)), p));
    }

    /// Positive theta applied to the standing zero pose (Z' = M * Z) must turn
    /// the player RIGHT: their physical forward points to the right of the old
    /// forward in game (standing) space.
    #[test]
    fn positive_theta_turns_the_player_right() {
        let z = M34::IDENTITY;
        let z2 = M34::yaw_about([0.0; 3], 0.3).mul(&z);
        let forward_raw = [0.0, 0.0, -1.0];
        let forward_game = z2.inverse_rigid().mul(&M34::IDENTITY).apply(forward_raw);
        // no translation involved, so apply on a direction is fine here
        assert!(forward_game[0] > 0.0, "forward moved left: {forward_game:?}");
    }

    #[test]
    fn yaw_reads_back() {
        let m = M34::yaw_about([0.0; 3], 0.5);
        assert!((m.yaw() - 0.5).abs() < 1e-6);
    }

    #[test]
    fn pose_round_trip() {
        let m = M34::yaw_about([0.4, 0.0, -1.2], 2.5).mul(&M34::from_pose(
            [0.1, 0.2, -0.3, 0.927_362],
            [0.5, 1.6, 0.25],
        ));
        let back = M34::from_pose(m.quaternion(), m.translation());
        for r in 0..3 {
            for c in 0..4 {
                assert!((m.m[r][c] - back.m[r][c]).abs() < 1e-4, "{m:?} vs {back:?}");
            }
        }
    }

    #[test]
    fn yaw_quaternion_matches_yaw_about() {
        let theta = 0.8f32;
        let (s, c) = (theta / 2.0).sin_cos();
        let from_q = M34::from_pose([0.0, s, 0.0, c], [0.0; 3]);
        let from_yaw = M34::yaw_about([0.0; 3], theta);
        for r in 0..3 {
            for col in 0..3 {
                assert!((from_q.m[r][col] - from_yaw.m[r][col]).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn angle_diff_wraps() {
        assert!((angle_diff(3.1, -3.1) - (6.2 - std::f32::consts::TAU)).abs() < 1e-5);
    }
}
