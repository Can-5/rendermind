use rmsf::{Material, PatternKind, V3};

/// Pixels are sRGB, three bytes each, rows from top to bottom.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Image {
    pub fn png(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, self.width, self.height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        // Writing to memory with a matching size cannot fail.
        encoder.write_header().and_then(|mut w| w.write_image_data(&self.pixels)).expect("PNG in memory");
        out
    }
}

const SIZE: u32 = 1024;

/// The colour texture of a patterned material. It repeats without a seam.
pub fn paint(material: &Material) -> Option<Image> {
    let p = material.pattern.as_ref()?;
    let mut pixels = Vec::with_capacity((SIZE * SIZE * 3) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (u, v) = (x as f32 / SIZE as f32, y as f32 / SIZE as f32);
            let mix = match p.kind {
                PatternKind::Wood => wood(u, v, p.seed),
                PatternKind::Mottle => smoothstep(0.35, 0.68, layers(u, v, [5, 5], 5, p.seed)),
                PatternKind::Planks => planks(u, v, p.seed),
            };
            pixels.extend(blend(material.color, p.color, mix).map(to_srgb));
        }
    }
    Some(Image { width: SIZE, height: SIZE, pixels })
}

fn wood(u: f32, v: f32, seed: u32) -> f32 {
    // Growth rings: bands across the grain, bent by slow noise.
    let bend = layers(u, v, [2, 5], 3, seed);
    let rings = 0.5 + 0.5 * ((v * 9.0 + bend * 2.6) * std::f32::consts::TAU).sin();
    let fibre = layers(u, v, [6, 180], 3, seed + 11);
    let pores = smoothstep(0.62, 0.80, layers(u, v, [14, 240], 2, seed + 23));
    (rings.powf(1.6) * 0.42 + (fibre - 0.25) * 0.75 + pores * 0.35).clamp(0.0, 1.0)
}

fn planks(u: f32, v: f32, seed: u32) -> f32 {
    const ROWS: f32 = 10.0;
    let row = (v * ROWS).floor();
    let tone = hash(row as i32, 7, seed);
    // Each board starts at its own place along the row.
    let along = (u + tone).fract();
    let edge = ((v * ROWS).fract() - 0.5).abs() * 2.0;
    let gap = smoothstep(0.965, 0.99, edge).max(smoothstep(0.9975, 0.999, (along - 0.5).abs() * 2.0));
    let grain = layers(u, v, [5, 160], 3, seed + 31);
    (tone * 0.38 + grain * 0.5 + gap * 0.8).clamp(0.0, 1.0)
}

fn blend(a: V3, b: V3, t: f32) -> V3 {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn to_srgb(linear: f32) -> u8 {
    let v = if linear <= 0.003_130_8 { linear * 12.92 } else { 1.055 * linear.powf(1.0 / 2.4) - 0.055 };
    (v * 255.0).round().clamp(0.0, 255.0) as u8
}

fn smoothstep(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Several sizes of smooth noise on top of each other, 0 to 1. `cells` is the number of repeats across the image.
fn layers(u: f32, v: f32, cells: [i32; 2], count: u32, seed: u32) -> f32 {
    let (mut sum, mut total, mut weight) = (0.0, 0.0, 1.0);
    for k in 0..count {
        sum += weight * noise(u, v, [cells[0] << k, cells[1] << k], seed.wrapping_add(k * 101));
        total += weight;
        weight *= 0.5;
    }
    sum / total
}

fn noise(u: f32, v: f32, cells: [i32; 2], seed: u32) -> f32 {
    let (x, y) = (u * cells[0] as f32, v * cells[1] as f32);
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (fx, fy) = (ease(x - x.floor()), ease(y - y.floor()));
    let at = |dx: i32, dy: i32| hash((ix + dx).rem_euclid(cells[0]), (iy + dy).rem_euclid(cells[1]), seed);
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * fx;
    let low = at(0, 1) + (at(1, 1) - at(0, 1)) * fx;
    top + (low - top) * fy
}

/// The same number for the same place, 0 to 1.
fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}

#[cfg(test)]
mod tests {
    use rmsf::Pattern;

    use super::*;

    #[test]
    fn patterns_repeat_without_a_seam_and_use_both_colours() {
        for kind in [PatternKind::Wood, PatternKind::Mottle] {
            let m = Material { color: [1.0; 3], metallic: 0.0, roughness: 0.5, emission: [0.0; 3], pattern: Some(Pattern { kind, color: [0.0; 3], size: 1.0, seed: 3 }) };
            let i = paint(&m).unwrap();
            assert_eq!(i, paint(&m).unwrap());
            let at = |x: u32, y: u32| f32::from(i.pixels[((y * SIZE + x) * 3) as usize]);
            let step = |a: &dyn Fn(u32) -> f32| (0..SIZE).map(a).sum::<f32>() / SIZE as f32;
            let seam = step(&|y| (at(SIZE - 1, y) - at(0, y)).abs());
            let inside = step(&|y| (at(500, y) - at(501, y)).abs());
            assert!(seam < inside * 2.0 + 2.0, "{kind:?}: seam {seam}, inside {inside}");
            let (lo, hi) = i.pixels.iter().fold((255, 0), |(l, h), p| (l.min(*p), h.max(*p)));
            assert!(hi - lo > 80, "{kind:?} is nearly flat: {lo} to {hi}");
        }
    }
}
