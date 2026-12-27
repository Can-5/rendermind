//! The network that reads a description.
//!
//! Words become sums of hashed letter groups, so endings and small typing errors do little harm.
//! Three convolutions let each word see its neighbours. Then every kind of sound looks for the words that
//! speak of it, and reads from there whether it is wanted, how strong, how fast and how far away.

use rmsf::SoundKind;

const BUCKETS: usize = 8192;
pub const DIM: usize = 40;
const KINDS: usize = SoundKind::ALL.len();
const DILATIONS: [usize; 3] = [1, 2, 1];
/// Presence, level, pace, distance.
pub const HEADS: usize = 4;
const MAX_TOKENS: usize = 40;

// Where each part begins in the list of parameters.
const CONV: usize = BUCKETS * DIM;
const CONV_SIZE: usize = 3 * DIM * DIM + DIM;
const QUERY: usize = CONV + DILATIONS.len() * CONV_SIZE;
const HEAD: usize = QUERY + KINDS * DIM;
const HEAD_SIZE: usize = HEADS * (DIM + 1);
pub const PARAMETERS: usize = HEAD + KINDS * HEAD_SIZE;

/// A word as the numbers of its letter groups.
pub type Token = Vec<u32>;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Output {
    /// Probability that the text asks for this sound.
    pub presence: f32,
    pub level: f32,
    pub pace: f32,
    pub distance: f32,
}

/// Splits into words, without capitals and accents, so that "Yağmur" and "yagmur" are one.
pub fn words(text: &str) -> Vec<String> {
    let mut plain = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'ı' => plain.push('i'),
            'ş' => plain.push('s'),
            'ğ' => plain.push('g'),
            'ç' => plain.push('c'),
            'ö' => plain.push('o'),
            'ü' | 'û' => plain.push('u'),
            'â' => plain.push('a'),
            'î' => plain.push('i'),
            // Second half of a lower-cased "İ".
            '\u{307}' | '\'' | '’' => {}
            c if c.is_alphanumeric() => plain.push(c),
            ',' | '.' | ';' => plain.push_str(" , "),
            _ => plain.push(' '),
        }
    }
    plain.split_whitespace().take(MAX_TOKENS).map(str::to_owned).collect()
}

pub fn tokens(text: &str) -> Vec<Token> {
    words(text).iter().map(|w| token(w)).collect()
}

fn token(word: &str) -> Token {
    let bucket = |s: &[char]| {
        let h = s.iter().fold(0x811c_9dc5_u32, |h, c| (h ^ *c as u32).wrapping_mul(0x0100_0193));
        (h ^ (h >> 13)) % BUCKETS as u32
    };
    let c: Vec<char> = std::iter::once('<').chain(word.chars()).chain(std::iter::once('>')).collect();
    let mut out = vec![bucket(&c)];
    for n in 3..=5 {
        if c.len() > n {
            out.extend(c.windows(n).map(bucket));
        }
    }
    out
}

pub struct Net {
    pub p: Vec<f32>,
}

/// Values from one run that the training step needs again.
struct Trace {
    /// Before the first and after every convolution, each `tokens * DIM`.
    h: Vec<Vec<f32>>,
    /// Output of each convolution before the residual sum.
    c: Vec<Vec<f32>>,
    /// For every kind, the weight of every token.
    attention: Vec<Vec<f32>>,
    /// For every kind, the weighted sum of the tokens.
    context: Vec<Vec<f32>>,
    out: Vec<[f32; HEADS]>,
}

pub struct Example {
    pub tokens: Vec<Token>,
    /// None where a sound may be there or not.
    pub wanted: Vec<Option<Output>>,
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn add(to: &mut [f32], from: &[f32], k: f32) {
    to.iter_mut().zip(from).for_each(|(a, b)| *a += b * k);
}

impl Net {
    pub fn random(mut unit: impl FnMut() -> f32) -> Self {
        let mut p: Vec<f32> = (0..PARAMETERS).map(|_| (unit() * 2.0 - 1.0) * 0.12).collect();
        // Nothing is present until something says so.
        (0..KINDS).for_each(|k| p[HEAD + k * HEAD_SIZE + DIM] = -2.0);
        Self { p }
    }

    pub fn run(&self, tokens: &[Token]) -> Vec<Output> {
        if tokens.is_empty() {
            return vec![Output::default(); KINDS];
        }
        let sure = |o: &[f32; HEADS]| Output { presence: sigmoid(o[0]), level: sigmoid(o[1]), pace: sigmoid(o[2]), distance: sigmoid(o[3]) };
        self.trace(tokens).out.iter().map(sure).collect()
    }

    fn conv(&self, layer: usize) -> &[f32] {
        &self.p[CONV + layer * CONV_SIZE..][..CONV_SIZE]
    }

    fn trace(&self, tokens: &[Token]) -> Trace {
        let n = tokens.len();
        let mut first = vec![0.0; n * DIM];
        for (t, token) in tokens.iter().enumerate() {
            for g in token {
                add(&mut first[t * DIM..][..DIM], &self.p[*g as usize * DIM..][..DIM], 1.0 / (token.len() as f32).sqrt());
            }
        }
        let mut h = vec![first];
        let mut c = Vec::new();
        for (layer, d) in DILATIONS.iter().enumerate() {
            let w = self.conv(layer);
            let x = &h[layer];
            let mut out = vec![0.0; n * DIM];
            for t in 0..n {
                for i in 0..DIM {
                    let mut v = w[3 * DIM * DIM + i];
                    for (side, source) in neighbours(t, *d, n) {
                        v += dot(&w[(side * DIM + i) * DIM..][..DIM], &x[source * DIM..][..DIM]);
                    }
                    out[t * DIM + i] = v;
                }
            }
            h.push(x.iter().zip(&out).map(|(x, c)| x + c.max(0.0)).collect());
            c.push(out);
        }
        let last = &h[DILATIONS.len()];
        let (mut attention, mut context, mut out) = (Vec::new(), Vec::new(), Vec::new());
        for k in 0..KINDS {
            let q = &self.p[QUERY + k * DIM..][..DIM];
            let score: Vec<f32> = (0..n).map(|t| dot(q, &last[t * DIM..][..DIM])).collect();
            let top = score.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let e: Vec<f32> = score.iter().map(|s| (s - top).exp()).collect();
            let sum: f32 = e.iter().sum();
            let a: Vec<f32> = e.iter().map(|v| v / sum).collect();
            let mut x = vec![0.0; DIM];
            a.iter().enumerate().for_each(|(t, a)| add(&mut x, &last[t * DIM..][..DIM], *a));
            let head = &self.p[HEAD + k * HEAD_SIZE..][..HEAD_SIZE];
            out.push(std::array::from_fn(|j| dot(&head[j * (DIM + 1)..][..DIM], &x) + head[j * (DIM + 1) + DIM]));
            attention.push(a);
            context.push(x);
        }
        Trace { h, c, attention, context, out }
    }

    /// Adds the slope of the error to `grad` and returns the error.
    pub fn learn(&self, example: &Example, grad: &mut [f32]) -> f32 {
        let n = example.tokens.len();
        if n == 0 {
            return 0.0;
        }
        let tr = self.trace(&example.tokens);
        let last = &tr.h[DILATIONS.len()];
        let mut dh = vec![0.0; n * DIM];
        let mut loss = 0.0;
        for (k, wanted) in example.wanted.iter().enumerate() {
            let Some(w) = wanted else { continue };
            let o = tr.out[k];
            let mut d = [0.0; HEADS];
            let p = sigmoid(o[0]);
            loss -= w.presence * p.max(1e-7).ln() + (1.0 - w.presence) * (1.0 - p).max(1e-7).ln();
            d[0] = p - w.presence;
            if w.presence > 0.5 {
                for (j, target) in [(1, w.level), (2, w.pace), (3, w.distance)] {
                    let v = sigmoid(o[j]);
                    loss += 4.0 * (v - target).powi(2);
                    d[j] = 8.0 * (v - target) * v * (1.0 - v);
                }
            }
            let head = HEAD + k * HEAD_SIZE;
            let mut dx = vec![0.0; DIM];
            for (j, d) in d.iter().enumerate() {
                let at = head + j * (DIM + 1);
                add(&mut dx, &self.p[at..][..DIM], *d);
                add(&mut grad[at..][..DIM], &tr.context[k], *d);
                grad[at + DIM] += d;
            }
            let mean = dot(&dx, &tr.context[k]);
            let q = QUERY + k * DIM;
            for t in 0..n {
                let a = tr.attention[k][t];
                let x = &last[t * DIM..][..DIM];
                let ds = a * (dot(&dx, x) - mean);
                add(&mut dh[t * DIM..][..DIM], &dx, a);
                add(&mut dh[t * DIM..][..DIM], &self.p[q..][..DIM], ds);
                add(&mut grad[q..][..DIM], x, ds);
            }
        }
        for (layer, dilation) in DILATIONS.iter().enumerate().rev() {
            let w = self.conv(layer);
            let at = CONV + layer * CONV_SIZE;
            let x = &tr.h[layer];
            let mut before = dh.clone();
            for t in 0..n {
                for i in 0..DIM {
                    let d = dh[t * DIM + i];
                    if tr.c[layer][t * DIM + i] <= 0.0 || d == 0.0 {
                        continue;
                    }
                    grad[at + 3 * DIM * DIM + i] += d;
                    for (side, source) in neighbours(t, *dilation, n) {
                        let row = (side * DIM + i) * DIM;
                        add(&mut before[source * DIM..][..DIM], &w[row..][..DIM], d);
                        add(&mut grad[at + row..][..DIM], &x[source * DIM..][..DIM], d);
                    }
                }
            }
            dh = before;
        }
        for (t, token) in example.tokens.iter().enumerate() {
            for g in token {
                add(&mut grad[*g as usize * DIM..][..DIM], &dh[t * DIM..][..DIM], 1.0 / (token.len() as f32).sqrt());
            }
        }
        loss
    }

    /// One byte for each number, with a scale for each part.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = b"RMS1".to_vec();
        for (from, to) in parts() {
            let top = self.p[from..to].iter().fold(1e-9_f32, |a, v| a.max(v.abs()));
            out.extend(top.to_le_bytes());
            out.extend(self.p[from..to].iter().map(|v| (v / top * 127.0).round() as i8 as u8));
        }
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let mut rest = bytes.strip_prefix(b"RMS1")?;
        let mut p = Vec::with_capacity(PARAMETERS);
        for (from, to) in parts() {
            let (top, data) = rest.split_first_chunk::<4>()?;
            let top = f32::from_le_bytes(*top);
            p.extend(data.get(..to - from)?.iter().map(|b| f32::from(*b as i8) / 127.0 * top));
            rest = &data[to - from..];
        }
        rest.is_empty().then_some(Self { p })
    }
}

/// Convolution inputs of a token: which of the three weights, and which token.
fn neighbours(t: usize, d: usize, n: usize) -> impl Iterator<Item = (usize, usize)> {
    [t.checked_sub(d), Some(t), Some(t + d).filter(|s| *s < n)].into_iter().enumerate().filter_map(|(side, s)| Some((side, s?)))
}

fn parts() -> Vec<(usize, usize)> {
    let mut edges = vec![0];
    edges.extend((0..=DILATIONS.len()).map(|l| CONV + l * CONV_SIZE));
    edges.extend((0..=KINDS).map(|k| HEAD + k * HEAD_SIZE));
    edges.windows(2).map(|w| (w[0], w[1])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::Rng;

    #[test]
    fn slopes_match_small_steps() {
        let mut rng = Rng::new(5);
        let mut net = Net::random(|| rng.unit());
        net.p.iter_mut().for_each(|v| *v *= 3.0);
        let mut wanted = vec![Some(Output::default()); KINDS];
        wanted[2] = Some(Output { presence: 1.0, level: 0.9, pace: 0.1, distance: 0.6 });
        wanted[5] = None;
        let example = Example { tokens: tokens("strong wind and distant fire at night"), wanted };
        let mut grad = vec![0.0; PARAMETERS];
        net.learn(&example, &mut grad);
        let embedded = example.tokens[1][0] as usize * DIM;
        let mut checked = 0;
        for i in (embedded..embedded + 8).chain((CONV..PARAMETERS).step_by(97)) {
            let old = net.p[i];
            let mut at = |v: f32| {
                net.p[i] = v;
                net.learn(&example, &mut vec![0.0; PARAMETERS])
            };
            let slope = (at(old + 0.004) - at(old - 0.004)) / 0.008;
            net.p[i] = old;
            assert!((slope - grad[i]).abs() < 0.02 + 0.03 * slope.abs(), "parameter {i}: {} should be {slope}", grad[i]);
            checked += usize::from(slope.abs() > 0.02);
        }
        assert!(checked > 30, "only {checked} parameters mattered");
    }

    #[test]
    fn letters_are_made_plain() {
        assert_eq!(words("İstanbul'da ŞİDDETLİ yağmur, IŞIK!"), ["istanbulda", "siddetli", "yagmur", ",", "isik"]);
        assert!(words("  ").is_empty());
    }

    #[test]
    fn saving_keeps_the_answers() {
        let mut rng = Rng::new(9);
        let net = Net::random(|| rng.unit());
        let back = Net::from_bytes(&net.to_bytes()).unwrap();
        for (a, b) in net.run(&tokens("rain")).iter().zip(back.run(&tokens("rain"))) {
            assert!((a.presence - b.presence).abs() < 0.03);
        }
        assert!(Net::from_bytes(b"RMS1 cut short").is_none());
    }
}
