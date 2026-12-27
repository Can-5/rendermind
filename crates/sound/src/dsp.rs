use std::f32::consts::TAU;

use crate::synth::RATE;

/// Small and repeatable. Not for secrets.
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        let mut r = Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03);
        r.next();
        r
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// A new source that has nothing in common with this one.
    pub fn split(&mut self) -> Self {
        Self::new(self.next())
    }
    /// 0 to 1.
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
    /// -1 to 1.
    pub fn noise(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
    /// Seconds until the next of events that come `rate` times a second at random.
    pub fn wait(&mut self, rate: f32) -> f32 {
        -(1.0 - self.unit()).max(1e-6).ln() / rate
    }
}

/// State variable filter: low, band and high output, and its frequency may change every sample.
#[derive(Clone, Default)]
pub struct Filter {
    a: f32,
    b: f32,
}

impl Filter {
    /// Returns (low, band, high). Band has a peak of 1.
    pub fn run(&mut self, x: f32, hz: f32, q: f32) -> (f32, f32, f32) {
        let g = (std::f32::consts::PI * (hz / RATE as f32).clamp(1e-5, 0.49)).tan();
        let k = 1.0 / q;
        let a1 = 1.0 / (1.0 + g * (g + k));
        let v3 = x - self.b;
        let v1 = a1 * self.a + g * a1 * v3;
        let v2 = self.b + g * a1 * self.a + g * g * a1 * v3;
        self.a = 2.0 * v1 - self.a;
        self.b = 2.0 * v2 - self.b;
        (v2, v1 * k, x - k * v1 - v2)
    }
    pub fn low(&mut self, x: f32, hz: f32) -> f32 {
        self.run(x, hz, 0.707).0
    }
    pub fn high(&mut self, x: f32, hz: f32) -> f32 {
        self.run(x, hz, 0.707).2
    }
    pub fn band(&mut self, x: f32, hz: f32, q: f32) -> f32 {
        self.run(x, hz, q).1
    }
}

/// Noise with equal energy per octave.
#[derive(Clone, Default)]
pub struct Pink([f32; 3]);

impl Pink {
    pub fn next(&mut self, rng: &mut Rng) -> f32 {
        let w = rng.noise();
        self.0[0] = 0.99765 * self.0[0] + w * 0.099_046;
        self.0[1] = 0.963 * self.0[1] + w * 0.296_516_4;
        self.0[2] = 0.57 * self.0[2] + w * 1.052_691_3;
        (self.0[0] + self.0[1] + self.0[2] + w * 0.1848) * 0.25
    }
}

/// Wanders smoothly between 0 and 1, reaching a new random value `hz` times a second.
pub struct Drift {
    from: f32,
    to: f32,
    at: f32,
    step: f32,
}

impl Drift {
    pub fn new(hz: f32, rng: &mut Rng) -> Self {
        Self { from: rng.unit(), to: rng.unit(), at: rng.unit(), step: hz / RATE as f32 }
    }
    pub fn next(&mut self, rng: &mut Rng) -> f32 {
        self.at += self.step;
        if self.at >= 1.0 {
            self.at -= 1.0;
            self.from = self.to;
            self.to = rng.unit();
        }
        let t = self.at * self.at * (3.0 - 2.0 * self.at);
        self.from + (self.to - self.from) * t
    }
}

/// Phase of a tone, 0 to 1.
#[derive(Clone, Default)]
pub struct Phase(pub f32);

impl Phase {
    pub fn step(&mut self, hz: f32) -> f32 {
        self.0 = (self.0 + hz / RATE as f32).fract();
        self.0
    }
    pub fn sine(&mut self, hz: f32) -> f32 {
        (self.step(hz) * TAU).sin()
    }
    /// Sawtooth without the harsh digital edge.
    pub fn saw(&mut self, hz: f32) -> f32 {
        let p = self.step(hz);
        let d = hz / RATE as f32;
        let edge = if p < d {
            let t = p / d;
            t + t - t * t - 1.0
        } else if p > 1.0 - d {
            let t = (p - 1.0) / d;
            t * t + t + t + 1.0
        } else {
            0.0
        };
        2.0 * p - 1.0 - edge
    }
}
