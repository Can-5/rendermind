use engine::Compiled;

use crate::RenderError;

/// Averages the images of one frame in linear light, which gives motion blur.
pub(crate) struct Blender {
    samples: u32,
    image: Vec<u8>,
    sum: Vec<u32>,
    to_linear: [u32; 256],
    to_srgb: Vec<u8>,
}

/// Linear values are whole numbers from 0 to this.
const ONE: u32 = 65_535;

impl Blender {
    pub fn new(compiled: &Compiled) -> Self {
        let size = compiled.width as usize * compiled.height as usize * 4;
        let linear = |v: f64| if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        let srgb = |v: f64| if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        Self {
            samples: compiled.samples,
            image: vec![0; size],
            sum: vec![0; if compiled.samples > 1 { size } else { 0 }],
            to_linear: std::array::from_fn(|i| (linear(i as f64 / 255.0) * f64::from(ONE)).round() as u32),
            to_srgb: (0..=ONE).map(|i| (srgb(f64::from(i) / f64::from(ONE)) * 255.0).round() as u8).collect(),
        }
    }

    /// Calls `next` once per sample and returns the finished frame.
    pub fn frame(&mut self, mut next: impl FnMut(&mut [u8]) -> Result<(), RenderError>) -> Result<&[u8], RenderError> {
        if self.samples == 1 {
            next(&mut self.image)?;
            return Ok(&self.image);
        }
        self.sum.fill(0);
        for _ in 0..self.samples {
            next(&mut self.image)?;
            self.sum.iter_mut().zip(&self.image).for_each(|(s, p)| *s += self.to_linear[*p as usize]);
        }
        let half = self.samples / 2;
        self.image.iter_mut().zip(&self.sum).for_each(|(p, s)| *p = self.to_srgb[((s + half) / self.samples) as usize]);
        Ok(&self.image)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blending_is_done_in_linear_light_and_keeps_still_images() {
        let mut b = Blender::new(&Compiled { job: "".into(), width: 64, height: 1, frames: 1, samples: 2 });
        let mut ramp: Vec<u8> = (0..=255).collect();
        assert_eq!(
            b.frame(|i| {
                i.copy_from_slice(&ramp);
                Ok(())
            })
            .unwrap(),
            &ramp[..]
        );
        let mut white = false;
        let out = b
            .frame(|i| {
                i.fill(if white { 255 } else { 0 });
                white = true;
                Ok(())
            })
            .unwrap();
        // Half the light of white is 188 in sRGB, not 128.
        assert!(out.iter().all(|p| *p == 188));
        ramp.clear();
    }
}
