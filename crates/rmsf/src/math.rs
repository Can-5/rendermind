pub type V3 = [f32; 3];
/// x, y, z, w
pub type Quat = [f32; 4];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn scale(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn length(a: V3) -> f32 {
    dot(a, a).sqrt()
}
/// A zero vector stays zero.
pub fn normalize(a: V3) -> V3 {
    let l = length(a);
    if l > 1e-12 { scale(a, 1.0 / l) } else { a }
}

pub(crate) fn quat_mul(a: Quat, b: Quat) -> Quat {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

pub(crate) fn quat_rotate(q: Quat, v: V3) -> V3 {
    let u = [q[0], q[1], q[2]];
    let t = scale(cross(u, v), 2.0);
    add(add(v, scale(t, q[3])), cross(u, t))
}

pub(crate) fn quat_normalize(q: Quat) -> Quat {
    let l = q.iter().map(|c| c * c).sum::<f32>().sqrt();
    if l > 1e-12 { q.map(|c| c / l) } else { [0.0, 0.0, 0.0, 1.0] }
}

pub(crate) fn slerp(a: Quat, mut b: Quat, t: f32) -> Quat {
    let mut d: f32 = a.iter().zip(&b).map(|(x, y)| x * y).sum();
    if d < 0.0 {
        b = b.map(|c| -c);
        d = -d;
    }
    let (wa, wb) = if d > 0.9995 {
        (1.0 - t, t)
    } else {
        let angle = d.acos();
        (((1.0 - t) * angle).sin() / angle.sin(), (t * angle).sin() / angle.sin())
    };
    quat_normalize([0, 1, 2, 3].map(|i| a[i] * wa + b[i] * wb))
}

/// Rotation that turns -Z towards `dir` and keeps +Y up as far as possible.
pub(crate) fn look_rotation(dir: V3) -> Quat {
    let back = scale(normalize(dir), -1.0);
    let up = if back[1].abs() > 0.9999 { [0.0, 0.0, -1.0] } else { [0.0, 1.0, 0.0] };
    let x = normalize(cross(up, back));
    let y = cross(back, x);
    // Rotation matrix with columns x, y, back.
    let (m00, m11, m22) = (x[0], y[1], back[2]);
    let trace = m00 + m11 + m22;
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [(y[2] - back[1]) / s, (back[0] - x[2]) / s, (x[1] - y[0]) / s, s / 4.0]
    } else if m00 > m11 && m00 > m22 {
        let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
        [s / 4.0, (y[0] + x[1]) / s, (back[0] + x[2]) / s, (y[2] - back[1]) / s]
    } else if m11 > m22 {
        let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
        [(y[0] + x[1]) / s, s / 4.0, (back[1] + y[2]) / s, (back[0] - x[2]) / s]
    } else {
        let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
        [(back[0] + x[2]) / s, (back[1] + y[2]) / s, s / 4.0, (x[1] - y[0]) / s]
    };
    quat_normalize(q)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look_rotation_turns_minus_z_to_the_target() {
        for dir in [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [-0.3, -0.8, 0.2], [0.0, -1.0, 0.0], [0.5, 0.5, -0.7], [0.0, 1.0, 0.0], [-1.0, 0.1, 0.9]] {
            let got = quat_rotate(look_rotation(dir), [0.0, 0.0, -1.0]);
            assert!(length(sub(got, normalize(dir))) < 1e-4, "{dir:?} gave {got:?}");
        }
    }
}
