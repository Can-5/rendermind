use std::f32::consts::{FRAC_PI_4, PI, TAU};

use rmsf::{SoundKind, SoundLayer};

use crate::dsp::{Drift, Filter, Phase, Pink, Rng};

/// Samples per second.
pub const RATE: usize = 48_000;
const SR: f32 = RATE as f32;

#[derive(Debug, Clone, PartialEq)]
pub struct Stereo {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
}

impl Stereo {
    pub fn silent(samples: usize) -> Self {
        Self { left: vec![0.0; samples], right: vec![0.0; samples] }
    }

    pub fn add(&mut self, other: &Self, start: usize, gain: f32) {
        for (to, from) in [(&mut self.left, &other.left), (&mut self.right, &other.right)] {
            to.iter_mut().skip(start).zip(from).for_each(|(a, b)| *a += b * gain);
        }
    }

    /// Adds one sound event. `sample` gets the time since its start in seconds. `pan` runs from -1 to 1.
    fn event(&mut self, start: f32, length: f32, pan: f32, mut sample: impl FnMut(f32) -> f32) {
        let a = (pan.clamp(-1.0, 1.0) + 1.0) * FRAC_PI_4;
        let (gl, gr) = (a.cos(), a.sin());
        let first = (start.max(0.0) * SR) as usize;
        let last = (first + (length * SR) as usize).min(self.left.len());
        for i in first..last {
            let v = sample((i - first) as f32 / SR);
            self.left[i] += v * gl;
            self.right[i] += v * gr;
        }
    }

    fn channels(&mut self) -> [&mut Vec<f32>; 2] {
        [&mut self.left, &mut self.right]
    }

    pub fn peak(&self) -> f32 {
        self.left.iter().chain(&self.right).fold(0.0, |a, v| a.max(v.abs()))
    }

    /// Loudness of the louder parts: the level that the loudest fifth of all 50 ms pieces reach.
    fn loudness(&self) -> f32 {
        let size = RATE / 20;
        let mut parts: Vec<f32> =
            self.left.chunks(size).zip(self.right.chunks(size)).map(|(l, r)| (l.iter().chain(r).map(|v| v * v).sum::<f32>() / (2 * l.len()) as f32).sqrt()).collect();
        parts.sort_by(f32::total_cmp);
        parts.get(parts.len() * 4 / 5).copied().unwrap_or(0.0)
    }

    /// Turns loud passages down smoothly, so nothing goes over -1 dB.
    pub fn limit(&mut self) {
        const TOP: f32 = 0.89;
        if self.peak() <= TOP {
            return;
        }
        // The gain falls 5 ms ahead of a peak and takes 200 ms to come back.
        let ahead = RATE / 200;
        let need: Vec<f32> = self.left.iter().zip(&self.right).map(|(l, r)| (TOP / l.abs().max(r.abs()).max(1e-9)).min(1.0)).collect();
        let mut gain = vec![1.0_f32; need.len()];
        let (fall, rise) = (1.0 / ahead as f32, 1.0 / (0.2 * SR));
        let mut g = 1.0_f32;
        for i in (0..need.len()).rev() {
            g = need[i].min(g + fall);
            gain[i] = g;
        }
        g = 1.0;
        for v in &mut gain {
            g = v.min(g + rise);
            *v = g;
        }
        for c in self.channels() {
            c.iter_mut().zip(&gain).for_each(|(v, g)| *v *= g);
        }
    }

    fn fade(&mut self, seconds: f32) {
        let n = ((seconds * SR) as usize).min(self.left.len() / 2);
        let len = self.left.len();
        for c in self.channels() {
            for i in 0..n {
                let g = i as f32 / n as f32;
                c[i] *= g;
                c[len - 1 - i] *= g;
            }
        }
    }
}

/// Plays the layers together. The same input always gives the same sound.
pub fn render(layers: &[SoundLayer], samples: usize, seed: u32) -> Stereo {
    let mut out = Stereo::silent(samples);
    if samples == 0 {
        return out;
    }
    for (i, l) in layers.iter().enumerate() {
        let mut rng = Rng::new(u64::from(seed) << 32 | (i as u64) << 8 | l.kind as u64);
        let mut s = Stereo::silent(samples);
        let p = Play { seconds: samples as f32 / SR, level: l.level, pace: l.pace };
        play(l.kind, &mut s, &p, &mut rng);
        far(&mut s, l.distance);
        let loud = s.loudness().max(s.peak() * 0.12);
        if loud > 1e-6 {
            // Level and distance move the volume over about 20 dB each way they are used.
            let db = target(l.kind) + (l.level - 0.5) * 18.0 - (l.distance - 0.3).max(0.0) * 16.0;
            out.add(&s, 0, 10f32.powf(db / 20.0) / loud);
        }
    }
    out.fade(0.03);
    out.limit();
    out
}

/// Loudness of a kind at half level, in dB.
fn target(kind: SoundKind) -> f32 {
    use SoundKind::*;
    match kind {
        Hum => -40.0,
        Crickets => -33.0,
        Clock | Birds | Wind | Crowd => -28.0,
        Music => -25.0,
        Rain | Stream | Fire | Footsteps | Traffic | Sea => -25.0,
        Bell | Whoosh => -26.0,
        Thunder | Engine | Knock => -21.0,
    }
}

struct Play {
    seconds: f32,
    level: f32,
    pace: f32,
}

fn play(kind: SoundKind, s: &mut Stereo, p: &Play, rng: &mut Rng) {
    match kind {
        SoundKind::Rain => rain(s, p, rng),
        SoundKind::Thunder => thunder(s, p, rng),
        SoundKind::Wind => wind(s, p, rng),
        SoundKind::Sea => sea(s, p, rng),
        SoundKind::Stream => stream(s, p, rng),
        SoundKind::Fire => fire(s, p, rng),
        SoundKind::Birds => birds(s, p, rng),
        SoundKind::Crickets => crickets(s, p, rng),
        SoundKind::Footsteps => footsteps(s, p, rng),
        SoundKind::Engine => engine(s, p, rng),
        SoundKind::Traffic => traffic(s, p, rng),
        SoundKind::Crowd => crowd(s, p, rng),
        SoundKind::Clock => clock(s, p, rng),
        SoundKind::Bell => bell(s, p, rng),
        SoundKind::Knock => knock(s, p, rng),
        SoundKind::Whoosh => whoosh(s, p, rng),
        SoundKind::Hum => hum(s, rng),
        SoundKind::Music => music(s, p, rng),
    }
}

/// Air takes the high tones away and adds echo. Volume is set afterwards.
fn far(s: &mut Stereo, distance: f32) {
    let cutoff = 18_000.0 * (900.0_f32 / 18_000.0).powf(distance.powf(1.3));
    for c in s.channels() {
        let (mut a, mut b, mut centre) = (Filter::default(), Filter::default(), Filter::default());
        // Below 20 Hz nothing is heard, but a constant offset would use up volume and click at the ends.
        c.iter_mut().for_each(|v| *v = centre.high(b.low(a.low(*v, cutoff), cutoff * 1.4), 20.0));
    }
    let wet = 0.08 + 0.55 * distance;
    let dry = s.clone();
    // Four delays that feed each other, each a different length on both sides.
    for (side, (c, input)) in s.channels().into_iter().zip([&dry.left, &dry.right]).enumerate() {
        let sizes = [1_433, 1_861, 2_371, 3_019].map(|n| n + side * 37);
        let mut lines = sizes.map(|n| vec![0.0_f32; n]);
        let mut damp = [0.0_f32; 4];
        for (i, v) in c.iter_mut().enumerate() {
            let o: [f32; 4] = std::array::from_fn(|k| lines[k][i % sizes[k]]);
            let half = o.iter().sum::<f32>() * 0.5;
            for k in 0..4 {
                damp[k] += 0.35 * ((o[k] - half) - damp[k]);
                lines[k][i % sizes[k]] = input[i] * 0.35 + damp[k] * 0.80;
            }
            *v += wet * (o[0] + o[1] + o[2] + o[3]) * 0.5;
        }
    }
}

/// Runs a continuous sound with separate noise on each side.
fn both(s: &mut Stereo, rng: &mut Rng, mut make: impl FnMut(&mut Rng) -> Box<dyn FnMut(&mut Rng) -> f32>) {
    for c in s.channels() {
        let mut next = make(rng);
        c.iter_mut().for_each(|v| *v += next(rng));
    }
}

/// Calls `f` with random times at an average `rate` per second.
fn scatter(seconds: f32, rate: f32, rng: &mut Rng, mut f: impl FnMut(f32, &mut Rng)) {
    let mut t = rng.wait(rate);
    while t < seconds {
        f(t, rng);
        t += rng.wait(rate);
    }
}

fn rain(s: &mut Stereo, p: &Play, rng: &mut Rng) {
    let heavy = p.level;
    both(s, rng, |rng| {
        let (mut h, mut l, mut body) = (Filter::default(), Filter::default(), Filter::default());
        let mut d = Drift::new(0.4, rng);
        Box::new(move |rng| {
            let n = rng.noise();
            let hiss = l.low(h.high(n, 1_200.0 - 600.0 * heavy), 7_500.0);
            (hiss * (0.05 + 0.10 * heavy) + body.low(n, 380.0) * 0.12 * heavy * heavy) * (0.85 + 0.3 * d.next(rng))
        })
    });
    // Single drops on the ground, each a short falling ring.
    scatter(p.seconds, 60.0 + 700.0 * heavy, rng, |t, rng| {
        let hz = rng.range(1_800.0, 7_500.0);
        let decay = rng.range(400.0, 1_500.0);
        let gain = rng.unit().powi(4) * 0.7 + 0.02;
        let mut o = Phase::default();
        let pan = rng.noise();
        s.event(t, 5.0 / decay, pan, |t| o.sine(hz * (1.0 - 12.0 * t)) * gain * (-decay * t).exp());
    });
}

fn thunder(s: &mut Stereo, p: &Play, rng: &mut Rng) {
    let gap = 13.0 - 9.0 * p.pace;
    let mut t = rng.range(0.3, 1.2);
    while t < p.seconds {
        let length = rng.range(4.0, 7.0);
        let pan = rng.range(-0.6, 0.6);
        // A strike is heard as several rolls, because its far end is further away.
        let rolls: Vec<(f32, f32, f32)> = (0..7).map(|k| (rng.range(0.0, 0.55) * length * (k as f32 / 6.0), rng.range(0.25, 0.9), rng.range(0.4, 1.0))).collect();
        let (mut low, mut low2, mut crack, mut brown) = (Filter::default(), Filter::default(), Filter::default(), 0.0_f32);
        let sharp = 0.25 + 0.75 * p.level;
        let mut r = rng.split();
        s.event(t, length, pan, |t| {
            let n = r.noise();
            brown = brown * 0.996 + n * 0.09;
            let env: f32 = rolls.iter().map(|(at, len, g)| if t > *at { g * (1.0 - (-(t - at) * 40.0).exp()) * (-(t - at) / len).exp() } else { 0.0 }).sum();
            let end = ((length - t) / 1.0).min(1.0);
            let rumble = low2.low(low.low(brown, 260.0), 420.0);
            let snap = crack.band(n, 1_300.0, 0.6) * (-t * 9.0).exp() * (0.6 + 0.4 * (t * 90.0).sin()) * sharp;
            (rumble * env * 1.4 + snap * 0.55) * end
        });
        t += gap * rng.range(0.7, 1.3);
    }
}

fn wind(s: &mut Stereo, p: &Play, rng: &mut Rng) {
    let hz = 0.18 + 0.7 * p.pace;
    // Both sides share the gusts, but not the noise.
    let shared = rng.split();
    let level = p.level;
    for c in s.channels() {
        let mut g = shared.clone();
        let (mut gust, mut fine, mut tone) = (Drift::new(hz, &mut g), Drift::new(hz * 4.3, &mut g), Drift::new(hz * 0.7, &mut g));
        let (mut pink, mut a, mut b, mut whistle) = (Pink::default(), Filter::default(), Filter::default(), Filter::default());
        for v in c.iter_mut() {
            let force = 0.75 * gust.next(&mut g) + 0.25 * fine.next(&mut g);
            let n = pink.next(rng);
            let center = 180.0 + 750.0 * force * (0.5 + level);
            let howl = whistle.band(n, 520.0 + 700.0 * tone.next(&mut g), 14.0) * level * force;
            *v += (b.low(a.band(n, center, 0.7), center * 2.5) + howl * 0.9) * (0.12 + force * force);
        }
    }
}

fn sea(s: &mut Stereo, p: &Play, rng: &mut Rng) {
    both(s, rng, |_| {
        let (mut brown, mut f) = (Pink::default(), Filter::default());
        Box::new(move |rng| f.low(brown.next(rng), 320.0) * 0.25)
    });
    let gap = 9.5 - 5.5 * p.pace;
    let mut t = -rng.range(0.0, 0.4) * gap;
    while t < p.seconds {
        let (up, down) = (gap * rng.range(0.28, 0.40), gap * rng.range(0.55, 0.80));
        let gain = rng.range(0.6, 1.0);
        let pan = rng.range(-0.5, 0.5);
        for side in [-0.8, 0.8] {
            let (mut a, mut b) = (Filter::default(), Filter::default());
            let mut r = rng.split();
            // A wave that began before the sound does starts in the middle.
            let skip = (-t).max(0.0);
            s.event(t, up + down - skip, (pan + side).clamp(-1.0, 1.0), |t| {
                let t = t + skip;
                let (env, open) = if t < up {
                    let x = t / up;
                    (x * x * x, x)
                } else {
                    let x = (t - up) / down;
                    ((1.0 - x).powf(1.8), 1.0 - 0.45 * x)
                };
                let n = r.noise();
                // The break is dark, the foam that runs out is bright.
                a.low(b.high(n, if t < up { 120.0 } else { 120.0 + 900.0 * (t - up) / down }), 350.0 + 5_500.0 * open * open) * env * gain * 0.6
            });
        }
        t += gap * rng.range(0.8, 1.2);
    }
}

fn stream(s: &mut Stereo, p: &Play, rng: &mut Rng) {
    both(s, rng, |rng| {
        let (mut a, mut b) = (Filter::default(), Filter::default());
        let mut d = Drift::new(2.5, rng);
        Box::new(move |rng| {
            let n = rng.noise();
            a.band(n, 700.0 + 500.0 * d.next(rng), 0.8) * 0.10 + b.band(n, 3_200.0, 0.7) * 0.035
        })
    });
    // Bubbles: tones that rise as they fade.
    scatter(p.seconds, 40.0 + 130.0 * (p.level + p.pace) / 2.0, rng, |t, rng| {
        let hz = 380.0 * (rng.unit() * 2.4).exp();
        let decay = hz * rng.range(0.03, 0.09);
        let gain = rng.range(0.1, 0.6).powi(2) * (600.0 / hz).sqrt();
        let mut o = Phase::default();
        let pan = rng.range(-0.9, 0.9);
        s.event(t, 6.0 / decay, pan, |t| o.sine(hz * (1.0 + decay * t * 0.10)) * gain * (-decay * t).exp() * (t * 900.0).min(1.0));
    });
}

fn fire(s: &mut Stereo, p: &Play, rng: &mut Rng) {
    let level = p.level;
    both(s, rng, |rng| {
        let (mut pink, mut a, mut b) = (Pink::default(), Filter::default(), Filter::default());
        let mut d = Drift::new(5.0, rng);
        Box::new(move |rng| {
            let n = pink.next(rng);
            let flutter = 0.5 + d.next(rng);
            a.low(n, 240.0) * flutter * (0.18 + 0.25 * level) + b.band(n, 1_500.0, 0.6) * 0.05 * flutter
        })
    });
    let rate = 7.0 + 26.0 * (p.level + p.pace) / 2.0;
    scatter(p.seconds, rate, rng, |t, rng| {
        // Crackles come in small groups.
        let group = 1 + (rng.unit().powi(2) * 5.0) as usize;
        let pan = rng.range(-0.7, 0.7);
        let mut at = t;
        for _ in 0..group {
            let hz = rng.range(900.0, 5_500.0);
            let decay = rng.range(250.0, 1_100.0);
            let gain = rng.unit().powi(3) * 1.3 + 0.05;
            let mut f = Filter::default();
            let mut r = rng.split();
            s.event(at, 6.0 / decay, pan, |t| f.band(r.noise(), hz, 2.0) * gain * (-decay * t).exp());
            at += rng.range(0.005, 0.05);
        }
    });
}

fn birds(s: &mut Stereo, p: &Play, rng: &mut Rng) {
    // Each bird has its own place, pitch and song.
    let count = 2 + (p.level * 4.0) as usize;
    for bird in 0..count {
        let base = rng.range(2_300.0, 5_200.0);
        let pan = rng.noise() * 0.9;
        let gain = rng.range(0.35, 1.0);
        let notes: Vec<(f32, f32, f32, f32)> = (0..2 + (rng.unit() * 4.0) as usize)
            .map(|_| (rng.range(0.05, 0.17), rng.range(0.85, 1.25), rng.range(-0.28, 0.28), if rng.unit() < 0.3 { rng.range(25.0, 60.0) } else { 0.0 }))
            .collect();
        let gap = rng.range(2.0, 4.5) * (1.7 - 1.2 * p.pace);
        let mut t = rng.range(0.0, 1.0) * gap * if bird == 0 { 0.2 } else { 1.0 };
        while t < p.seconds {
            for _ in 0..1 + (rng.unit() * 2.5) as usize {
                for (length, pitch, slide, trill) in &notes {
                    let mut o = Phase::default();
                    let hz = base * pitch * rng.range(0.985, 1.015);
                    s.event(t, *length, pan, |t| {
                        let x = t / length;
                        let f = hz * (1.0 + slide * (x - 0.5) + 0.05 * (TAU * trill * t).sin());
                        let v = o.sine(f);
                        (v + 0.12 * v * v * v) * (PI * x).sin().powi(2) * gain
                    });
                    t += length + rng.range(0.02, 0.07);
                }
                t += rng.range(0.08, 0.25);
            }
            t += gap * rng.range(0.6, 1.5);
        }
    }
}

fn crickets(s: &mut Stereo, p: &Play, rng: &mut Rng) {
    for _ in 0..3 + (p.level * 6.0) as usize {
        let hz = rng.range(3_900.0, 4_900.0);
        let gain = rng.range(0.2, 1.0);
        let pan = rng.noise();
        let every = (0.62 - 0.32 * p.pace) * rng.range(0.9, 1.1);
        let mut t = rng.range(0.0, every);
        let mut rest = rng.range(3.0, 12.0);
        while t < p.seconds {
            let mut o = Phase::default();
            // Three strokes of the wing.
            s.event(t, 0.075, pan, |t| {
                let stroke = (t / 0.025).fract();
                o.sine(hz * (1.0 - 0.6 * t)) * (PI * stroke).sin().powi(2) * gain * (0.7 + 4.0 * t)
            });
            t += every * rng.range(0.97, 1.03);
            rest -= every;
            if rest < 0.0 {
                t += rng.range(0.5, 2.0);
                rest = rng.range(3.0, 12.0);
            }
        }
    }
}

fn footsteps(s: &mut Stereo, p: &Play, rng: &mut Rng) {
    let every = 0.82 - 0.50 * p.pace;
    let mut t = rng.range(0.1, 0.3);
    let mut left = true;
    while t < p.seconds {
        let force = rng.range(0.75, 1.0);
        let body = rng.range(78.0, 95.0) * if left { 1.0 } else { 1.06 };
        let pan = if left { -0.14 } else { 0.14 };
        let heel = |s: &mut Stereo, at: f32, g: f32, tone: f32, rng: &mut Rng| {
            let (mut f, mut h, mut o) = (Filter::default(), Filter::default(), Phase::default());
            let mut r = rng.split();
            s.event(at, 0.16, pan, |t| {
                let n = r.noise();
                let thump = o.sine(body * (1.0 + 1.2 * (-t * 60.0).exp())) * (-t * 38.0).exp();
                let tap = f.band(n, tone, 1.3) * (-t * 85.0).exp();
                let grit = h.high(n, 3_000.0) * (-t * 55.0).exp() * 0.10;
                (thump * 0.8 + tap * 0.9 + grit) * g * (t * 2_500.0).min(1.0)
            });
        };
        let tone = rng.range(900.0, 1_300.0);
        heel(s, t, force, tone, rng);
        // The front of the foot follows, sooner when walking fast.
        heel(s, t + every * rng.range(0.13, 0.17), force * 0.45, tone * 1.5, rng);
        t += every * rng.range(0.96, 1.04);
        left = !left;
    }
}

fn engine(s: &mut Stereo, p: &Play, rng: &mut Rng) {
    let base = 26.0 + 85.0 * p.pace;
    let mut rev = Drift::new(0.35, rng);
    let mut shake = Drift::new(17.0, rng);
    let mut o = Phase::default();
    let mut half = Phase::default();
    let (mut body, mut pipe, mut hiss, mut top) = (Filter::default(), Filter::default(), Filter::default(), Filter::default());
    let seconds = p.seconds;
    let mut r = rng.clone();
    let drive = 1.5 + 3.0 * p.level;
    let mono = |_: f32| {
        // The engine turns a little faster and slower, as under a foot.
        let hz = base * (0.88 + 0.30 * rev.next(&mut r)) * (1.0 + 0.02 * (shake.next(&mut r) - 0.5));
        let x = o.step(hz);
        // Each firing is a sharp push that fades before the next; every second one is weaker.
        let weak = 0.78 + 0.22 * (half.step(hz / 2.0) * TAU).sin();
        let push = (-x * 7.0).exp() * (1.0 - (-x * 60.0).exp()) * weak - 0.13;
        let n = r.noise();
        let raw = push * 2.0 + n * 0.10 * (-x * 5.0).exp();
        let v = body.low(raw, 420.0 + hz * 7.0) + pipe.band(raw, 95.0 + hz * 1.2, 2.2) * 0.8;
        top.low((v * drive).tanh(), 5_200.0) * 0.6 + hiss.band(n, 2_600.0, 0.8) * 0.02
    };
    s.event(0.0, seconds, 0.0, mono);
}

fn traffic(s: &mut Stereo, p: &Play, rng: &mut Rng) {
    both(s, rng, |rng| {
        let (mut pink, mut a) = (Pink::default(), Filter::default());
        let mut d = Drift::new(0.3, rng);
        Box::new(move |rng| a.low(pink.next(rng), 260.0) * (0.15 + 0.12 * d.next(rng)))
    });
    let rate = 0.16 + 0.55 * (p.level + p.pace) / 2.0;
    let mut times = vec![rng.range(0.3, 1.5)];
    scatter(p.seconds, rate, rng, |t, _| times.push(t));
    for middle in times {
        let width = rng.range(0.55, 1.2) * (1.4 - 0.7 * p.pace);
        let way = if rng.unit() < 0.5 { -1.0 } else { 1.0 };
        let gain = rng.range(0.4, 1.0);
        let hum = rng.range(65.0, 120.0);
        // The car passes at the middle: loudest there, and its pitch falls.
        for side in [-1.0_f32, 1.0] {
            let (mut a, mut b, mut o) = (Filter::default(), Filter::default(), Phase::default());
            let mut r = rng.split();
            let start = middle - width * 4.0;
            let skip = (-start).max(0.0);
            s.event(start, width * 8.0 - skip, side, |t| {
                let x = (t + skip - width * 4.0) / width;
                let near = 1.0 / (1.0 + x * x);
                let place = 0.5 + 0.5 * side * way * (x * 0.8).tanh();
                let doppler = 1.0 - 0.06 * (x * 1.2).tanh();
                let ends = (4.0 - x.abs()).clamp(0.0, 1.0);
                let n = r.noise();
                let tyres = b.low(a.high(n, 250.0), 500.0 + 3_200.0 * near) * near * 0.55;
                let motor = o.saw(hum * doppler) * near * near * 0.12;
                (tyres + motor) * gain * ends * (0.25 + 0.75 * place)
            });
        }
    }
}

fn crowd(s: &mut Stereo, p: &Play, rng: &mut Rng) {
    // First two resonances of some vowels.
    const VOWELS: [(f32, f32); 6] = [(730.0, 1_150.0), (530.0, 1_840.0), (300.0, 2_250.0), (440.0, 1_020.0), (320.0, 870.0), (640.0, 1_550.0)];
    for _ in 0..10 + (p.level * 14.0) as usize {
        let pitch = if rng.unit() < 0.5 { rng.range(95.0, 140.0) } else { rng.range(170.0, 235.0) };
        let gain = rng.unit().powi(2) + 0.15;
        let pan = rng.noise();
        let mut t = rng.range(0.0, 1.5);
        while t < p.seconds {
            // A phrase of a few syllables, falling at the end, then a pause.
            let count = 3 + (rng.unit() * 9.0) as usize;
            for k in 0..count {
                let length = rng.range(0.11, 0.24) * (1.25 - 0.5 * p.pace);
                let (f1, f2) = VOWELS[(rng.unit() * 6.0) as usize % 6];
                let hz = pitch * (1.12 - 0.22 * k as f32 / count as f32) * rng.range(0.94, 1.08);
                let (mut o, mut a, mut b, mut c) = (Phase(rng.unit()), Filter::default(), Filter::default(), Filter::default());
                let breath = rng.unit() < 0.3;
                let mut r = rng.split();
                s.event(t, length, pan, |t| {
                    let x = t / length;
                    let v = o.saw(hz * (1.0 + 0.05 * (x * PI).sin()));
                    let voice = a.band(v, f1, 6.0) + 0.55 * b.band(v, f2, 9.0);
                    let edge = if breath { c.band(r.noise(), 4_200.0, 1.0) * (-t * 45.0).exp() * 0.25 } else { 0.0 };
                    (voice * (PI * x).sin().sqrt() + edge) * gain
                });
                t += length * rng.range(0.85, 1.05);
            }
            t += rng.range(0.3, 2.2);
        }
    }
}

fn clock(s: &mut Stereo, p: &Play, rng: &mut Rng) {
    // Half pace is one tick a second.
    let every = 2f32.powf(1.0 - 2.0 * p.pace);
    let mut t = 0.15;
    let mut tick = true;
    while t < p.seconds {
        let tones = if tick { [2_350.0, 3_900.0, 6_100.0] } else { [1_900.0, 3_250.0, 5_200.0] };
        for (at, g) in [(0.0, 1.0), (0.021, 0.35)] {
            let mut f = [Filter::default(), Filter::default(), Filter::default()];
            let mut r = rng.clone();
            s.event(t + at, 0.06, 0.0, |t| {
                let hit = if t < 0.0012 { r.noise() } else { 0.0 };
                tones.iter().zip(&mut f).map(|(hz, f)| f.band(hit, *hz, 22.0)).sum::<f32>() * 6.0 * g
            });
        }
        t += every;
        tick = !tick;
    }
}

fn bell(s: &mut Stereo, p: &Play, rng: &mut Rng) {
    // Frequency compared with the strike tone, loudness, and seconds to fade.
    const PARTS: [(f32, f32, f32); 9] =
        [(0.5, 0.6, 7.0), (1.0, 0.8, 4.5), (1.183, 0.7, 3.8), (1.506, 0.4, 3.0), (2.0, 0.9, 2.6), (2.514, 0.3, 1.5), (2.662, 0.25, 1.3), (3.011, 0.3, 1.0), (4.166, 0.2, 0.6)];
    let base = rng.range(360.0, 480.0);
    let every = 4.2 - 2.8 * p.pace;
    let mut t = 0.1;
    while t < p.seconds {
        for (ratio, gain, fade) in PARTS {
            // Two tones close together beat, as in a cast bell.
            for detune in [0.9993, 1.0007] {
                let mut o = Phase::default();
                let pan = rng.range(-0.25, 0.25);
                s.event(t, fade * 4.0, pan, |t| o.sine(base * ratio * detune) * gain * (-t / fade * 1.6).exp() * (t * 1_500.0).min(1.0) * 0.5);
            }
        }
        t += every;
    }
}

fn knock(s: &mut Stereo, p: &Play, rng: &mut Rng) {
    let every = 0.36 - 0.22 * p.pace;
    let mut t = 0.25;
    while t < p.seconds {
        for k in 0..3 {
            let g = rng.range(0.8, 1.0) * if k == 2 { 1.1 } else { 0.95 };
            let mut f = [Filter::default(), Filter::default(), Filter::default(), Filter::default()];
            let mut r = rng.split();
            s.event(t, 0.3, 0.0, |t| {
                let hit = r.noise() * (-t * 900.0).exp();
                let wood: f32 =
                    [(145.0, 9.0, 1.6), (310.0, 10.0, 1.0), (560.0, 9.0, 0.6), (1_150.0, 5.0, 0.3)].iter().zip(&mut f).map(|((hz, q, g), f)| f.band(hit, *hz, *q) * g).sum();
                wood * g * 4.0
            });
            t += every * rng.range(0.94, 1.06);
        }
        t += rng.range(1.6, 2.8);
    }
}

fn whoosh(s: &mut Stereo, p: &Play, rng: &mut Rng) {
    let length = 1.5 - 1.1 * p.pace;
    let mut t = 0.15;
    while t < p.seconds {
        let way = if rng.unit() < 0.5 { -1.0 } else { 1.0 };
        for side in [-1.0_f32, 1.0] {
            let (mut a, mut b) = (Filter::default(), Filter::default());
            let mut r = rng.split();
            s.event(t, length, side, |t| {
                let x = t / length;
                // Rises slowly, passes at two thirds, and is gone quickly.
                let env = if x < 0.62 { (x / 0.62).powi(3) } else { ((1.0 - x) / 0.38).powi(2) };
                let hz = 350.0 + 2_600.0 * env;
                let n = r.noise();
                let place = 0.5 + 0.5 * side * way * ((x - 0.62) * 6.0).tanh();
                (a.band(n, hz, 1.4) + b.band(n, hz * 2.3, 1.2) * 0.4) * env * (0.3 + 0.7 * place)
            });
        }
        t += length + rng.range(1.8, 3.2);
    }
}

fn hum(s: &mut Stereo, rng: &mut Rng) {
    both(s, rng, |_| {
        let (mut pink, mut a) = (Pink::default(), Filter::default());
        let mut tones = [Phase::default(), Phase::default(), Phase::default()];
        Box::new(move |rng| {
            let mains: f32 = tones.iter_mut().zip([(50.0, 0.05), (100.0, 0.07), (200.0, 0.015)]).map(|(o, (hz, g))| o.sine(hz) * g).sum();
            a.low(pink.next(rng), 650.0) * 0.4 + mains
        })
    });
}

fn music(s: &mut Stereo, p: &Play, rng: &mut Rng) {
    // Quiet chords in A minor: Am, F, C, G, in half steps from A.
    const CHORDS: [[i32; 4]; 4] = [[0, 7, 12, 15], [-4, 8, 12, 15], [3, 10, 15, 19], [-2, 5, 14, 17]];
    let length = 6.0 - 3.6 * p.pace;
    let root = 110.0 * 2f32.powf((rng.unit() * 5.0).floor() / 12.0);
    let mut t = 0.0;
    let mut k = 0;
    while t < p.seconds {
        for (i, step) in CHORDS[k % 4].iter().enumerate() {
            let hz = root * 2f32.powf(*step as f32 / 12.0);
            for detune in [-0.0025, 0.0, 0.0028_f32] {
                let (mut o, mut f) = (Phase(rng.unit()), Filter::default());
                let hold = length + 1.2;
                s.event(t, hold, detune * 280.0, |t| {
                    let env = (t / 1.2).min(1.0) * ((hold - t) / 1.2).min(1.0);
                    f.low(o.saw(hz * (1.0 + detune)), 350.0 + 900.0 * env) * env * if i == 0 { 0.22 } else { 0.13 }
                });
            }
        }
        // A soft note from the chord on every beat.
        for beat in 0..4 {
            let step = CHORDS[k % 4][1 + (rng.unit() * 3.0) as usize % 3] + 12;
            let hz = root * 2f32.powf(step as f32 / 12.0);
            let mut o = Phase::default();
            let pan = rng.range(-0.5, 0.5);
            s.event(t + length * beat as f32 / 4.0, 2.4, pan, |t| {
                let v = o.sine(hz);
                (v + 0.25 * (2.0 * PI * hz * 2.0 * t).sin() * (-t * 5.0).exp()) * (-t * 2.2).exp() * (t * 120.0).min(1.0) * ((2.4 - t) * 5.0).min(1.0) * 0.16
            });
        }
        t += length;
        k += 1;
    }
}
