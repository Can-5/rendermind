use std::f32::consts::{PI, TAU};

use rmsf::{Shape, V3, add, cross, dot, length, normalize, scale, sub};

/// Triangles wind counter-clockwise seen from outside. UVs are in metres.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Mesh {
    pub positions: Vec<V3>,
    pub normals: Vec<V3>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

const AROUND: usize = 64;

pub(crate) fn build(shape: &Shape) -> Mesh {
    match shape {
        Shape::Box { size, bevel } => rounded_box(*size, *bevel),
        Shape::Sphere { radius } => {
            let n = AROUND / 2;
            let ring = |i: usize| {
                let a = PI * i as f32 / n as f32;
                // The poles must be exactly on the axis.
                [if i == 0 || i == n { 0.0 } else { radius * a.sin() }, radius - radius * a.cos()]
            };
            lathe(&(0..=n).map(ring).collect::<Vec<_>>(), true, 1)
        }
        Shape::Cylinder { radius, height } => lathe(&[[0.0, 0.0], [*radius, 0.0], [*radius, *height], [0.0, *height]], false, 1),
        Shape::Lathe { outline, smooth } => lathe(outline, *smooth, 6),
        Shape::Sweep { path, radius, end_radius } => sweep(path, *radius, end_radius.unwrap_or(*radius)),
    }
}

impl Mesh {
    fn vertex(&mut self, p: V3, n: V3, uv: [f32; 2]) -> u32 {
        self.positions.push(p);
        self.normals.push(normalize(n));
        self.uvs.push(uv);
        self.positions.len() as u32 - 1
    }

    /// Adds a triangle, unless two corners are at the same place.
    fn triangle(&mut self, t: [u32; 3]) {
        let p = t.map(|i| self.positions[i as usize]);
        if p[0] != p[1] && p[1] != p[2] && p[2] != p[0] {
            self.indices.extend(t);
        }
    }

    /// Corners counter-clockwise.
    fn quad(&mut self, q: [u32; 4]) {
        self.triangle([q[0], q[1], q[2]]);
        self.triangle([q[0], q[2], q[3]]);
    }
}

fn rounded_box(size: V3, bevel: f32) -> Mesh {
    let half = scale(size, 0.5);
    let arc = if bevel > 0.0 { 4 } else { 0 };
    // Positions along one axis: the first rounded edge, then the second.
    let line = |axis: usize| -> Vec<f32> {
        let h = half[axis];
        let corner = |k: usize| bevel * (1.0 - (PI / 4.0 * (1.0 - k as f32 / arc.max(1) as f32)).tan());
        let mut v: Vec<f32> = (0..=arc).map(|k| if k == 0 { -h } else { -h + corner(k) }).collect();
        let far: Vec<f32> = v.iter().rev().map(|x| -x).collect();
        v.extend(far);
        v
    };
    let long = if size[0] >= size[1] && size[0] >= size[2] {
        0
    } else if size[1] >= size[2] {
        1
    } else {
        2
    };
    let mut m = Mesh::default();
    for axis in 0..3 {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let (us, vs) = (line(u), line(v));
        for side in [-1.0, 1.0] {
            let first = m.positions.len() as u32;
            for &b in &vs {
                for &a in &us {
                    let mut p = [0.0; 3];
                    p[axis] = side * half[axis];
                    p[u] = a;
                    p[v] = b;
                    let mut normal = [0.0; 3];
                    normal[axis] = side;
                    if bevel > 0.0 {
                        let core = [0, 1, 2].map(|i| p[i].clamp(-(half[i] - bevel), half[i] - bevel));
                        normal = normalize(sub(p, core));
                        p = add(core, scale(normal, bevel));
                    }
                    // Grain runs along the longest side; faces across it show the end.
                    let uv = if v == long { [b, a] } else { [a, b] };
                    // Each face gets its own part of the pattern.
                    let shift = 0.37 * axis as f32 + if side > 0.0 { 0.19 } else { 0.0 };
                    m.vertex([p[0], p[1] + half[1], p[2]], normal, [uv[0], uv[1] + shift]);
                }
            }
            let w = us.len() as u32;
            for j in 0..vs.len() as u32 - 1 {
                for i in 0..w - 1 {
                    let q = [first + j * w + i, first + j * w + i + 1, first + (j + 1) * w + i + 1, first + (j + 1) * w + i];
                    m.quad(if side > 0.0 { q } else { [q[3], q[2], q[1], q[0]] });
                }
            }
        }
    }
    m
}

/// Point on a smooth curve through `points`, between point `i` and the next.
fn curve<const N: usize>(points: &[[f32; N]], i: usize, t: f32) -> [f32; N] {
    let at = |k: isize| points[k.clamp(0, points.len() as isize - 1) as usize];
    let i = i as isize;
    let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
    std::array::from_fn(|k| {
        let (a, b, c, d) = (a[k], b[k], c[k], d[k]);
        b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
    })
}

fn refine<const N: usize>(points: &[[f32; N]], steps: usize) -> Vec<[f32; N]> {
    let mut out: Vec<[f32; N]> = (0..points.len() - 1).flat_map(|i| (0..steps).map(move |s| curve(points, i, s as f32 / steps as f32))).collect();
    out.push(points[points.len() - 1]);
    out
}

fn lathe(outline: &[[f32; 2]], smooth: bool, steps: usize) -> Mesh {
    let mut line = if smooth && steps > 1 { refine(outline, steps) } else { outline.to_vec() };
    line.iter_mut().for_each(|p| p[0] = p[0].max(0.0));
    line.dedup();
    // The outline may run up or down; outside is on its right when it runs up.
    let area: f32 = line.windows(2).map(|w| (w[1][1] - w[0][1]) * (w[0][0] + w[1][0])).sum();
    if area < 0.0 {
        line.reverse();
    }
    let mut m = Mesh::default();
    let widest = line.iter().fold(0.0_f32, |a, p| a.max(p[0]));
    let mut travelled = 0.0;
    let outward = |a: [f32; 2], b: [f32; 2]| {
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = d[0].hypot(d[1]).max(1e-12);
        [d[1] / l, -d[0] / l]
    };
    let ring = |m: &mut Mesh, p: [f32; 2], n: [f32; 2], v: f32| -> u32 {
        let first = m.positions.len() as u32;
        for k in 0..=AROUND {
            // The seam uses the same angle twice, so both sides meet exactly.
            let a = TAU * (k % AROUND) as f32 / AROUND as f32;
            let (s, c) = a.sin_cos();
            m.vertex([p[0] * c, p[1], p[0] * s], [n[0] * c, n[1], n[0] * s], [TAU * widest * k as f32 / AROUND as f32, v]);
        }
        first
    };
    let mut rows = Vec::new();
    for i in 0..line.len() - 1 {
        let (a, b) = (line[i], line[i + 1]);
        let step = (b[0] - a[0]).hypot(b[1] - a[1]);
        let flat = outward(a, b);
        let (na, nb) = if smooth {
            // On the axis a smooth surface is level.
            let at = |k: usize| {
                if line[k][0] == 0.0 {
                    return [0.0, if k == 0 { -1.0 } else { 1.0 }];
                }
                outward(line[k.saturating_sub(1)], line[(k + 1).min(line.len() - 1)])
            };
            (at(i), at(i + 1))
        } else {
            (flat, flat)
        };
        rows.push((ring(&mut m, a, na, travelled), ring(&mut m, b, nb, travelled + step)));
        travelled += step;
    }
    for (a, b) in rows {
        for k in 0..AROUND as u32 {
            m.quad([a + k, b + k, b + k + 1, a + k + 1]);
        }
    }
    m
}

fn sweep(path: &[V3], radius: f32, end: f32) -> Mesh {
    const SIDES: u32 = 20;
    let line = refine(path, 8);
    let last = line.len() - 1;
    let forward = |i: usize| normalize(sub(line[(i + 1).min(last)], line[i.saturating_sub(1)]));
    let mut m = Mesh::default();
    let first = forward(0);
    let helper = if first[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let mut side = normalize(cross(helper, first));
    let mut travelled = 0.0;
    let mut rings = Vec::new();
    for i in 0..=last {
        let f = forward(i);
        // Carry the frame along, so the tube does not twist.
        side = normalize(sub(side, scale(f, dot(side, f))));
        let up = cross(f, side);
        if i > 0 {
            travelled += length(sub(line[i], line[i - 1]));
        }
        let r = radius + (end - radius) * i as f32 / last as f32;
        let start = m.positions.len() as u32;
        for k in 0..=SIDES {
            let (s, c) = (TAU * (k % SIDES) as f32 / SIDES as f32).sin_cos();
            let n = add(scale(side, c), scale(up, s));
            m.vertex(add(line[i], scale(n, r)), n, [travelled, TAU * radius * k as f32 / SIDES as f32]);
        }
        rings.push(start);
    }
    for w in rings.windows(2) {
        for k in 0..SIDES {
            m.quad([w[0] + k, w[0] + k + 1, w[1] + k + 1, w[1] + k]);
        }
    }
    for (ring, center, n, back) in [(rings[0], line[0], scale(forward(0), -1.0), true), (rings[last], line[last], forward(last), false)] {
        let c = m.vertex(center, n, [0.0, 0.0]);
        let edge: Vec<u32> = (0..=SIDES).map(|k| m.vertex(m.positions[(ring + k) as usize], n, [0.0, 0.0])).collect();
        for w in edge.windows(2) {
            m.triangle(if back { [c, w[1], w[0]] } else { [c, w[0], w[1]] });
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    /// Checks that every edge is shared by two triangles in opposite directions, and returns the volume.
    fn closed_volume(m: &Mesh, name: &str) -> f32 {
        let place = |i: u32| m.positions[i as usize].map(|v| (f64::from(v) * 1e6).round() as i64);
        let mut edges: HashMap<_, i32> = HashMap::new();
        let mut volume = 0.0;
        for t in m.indices.chunks(3) {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                *edges.entry((place(a), place(b))).or_default() += 1;
            }
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.positions[i as usize]);
            volume += dot(a, cross(b, c)) / 6.0;
            let face = cross(sub(b, a), sub(c, a));
            let normal = add(add(m.normals[t[0] as usize], m.normals[t[1] as usize]), m.normals[t[2] as usize]);
            assert!(dot(face, normal) >= 0.0, "{name}: a normal points inwards");
        }
        for (&(a, b), n) in &edges {
            assert_eq!(edges.get(&(b, a)), Some(n), "{name}: open edge at {a:?}");
        }
        assert_eq!(m.positions.len(), m.normals.len());
        assert_eq!(m.positions.len(), m.uvs.len());
        volume
    }

    #[test]
    fn shapes_are_closed_and_have_the_right_volume() {
        let cases = [
            ("box", Shape::Box { size: [2.0, 1.0, 0.5], bevel: 0.0 }, 1.0, 0.001),
            ("rounded box", Shape::Box { size: [1.0, 1.0, 1.0], bevel: 0.05 }, 1.0, 0.02),
            ("ball from a box", Shape::Box { size: [1.0, 1.0, 1.0], bevel: 0.5 }, PI / 6.0, 0.03),
            ("sphere", Shape::Sphere { radius: 1.0 }, 4.0 / 3.0 * PI, 0.01),
            ("cylinder", Shape::Cylinder { radius: 0.5, height: 2.0 }, PI / 2.0, 0.01),
            ("lathe downwards", Shape::Lathe { outline: vec![[0.0, 1.0], [0.5, 1.0], [0.5, 0.0], [0.0, 0.0]], smooth: false }, PI / 4.0, 0.01),
            ("sweep", Shape::Sweep { path: vec![[0.0; 3], [0.0, 1.0, 0.0], [0.0, 2.0, 0.0]], radius: 0.1, end_radius: None }, 0.02 * PI, 0.03),
        ];
        for (name, shape, want, tolerance) in cases {
            let got = closed_volume(&build(&shape), name);
            assert!((got / want - 1.0).abs() < tolerance, "{name}: volume {got}, expected {want}");
        }
    }

    #[test]
    fn every_shape_of_the_example_is_closed_and_stands_on_the_ground() {
        let scene = rmsf::from_json(include_str!("../../../examples/apple/scene.rmsf.json")).unwrap();
        for n in &scene.nodes {
            let rmsf::Content::Shape { shape, .. } = &n.content else { continue };
            let m = build(shape);
            assert!(closed_volume(&m, &n.id) > 0.0, "{} is inside out", n.id);
            if !matches!(shape, Shape::Sweep { .. }) {
                let low = m.positions.iter().fold(f32::INFINITY, |a, p| a.min(p[1]));
                assert!(low.abs() < 5e-4, "{} starts at {low}", n.id);
            }
        }
    }
}
