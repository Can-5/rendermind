use rmsf::{SoundKind, SoundLayer};
use sound::{RATE, Stereo, render, understand, write_wav};

fn one(kind: SoundKind, level: f32, pace: f32, distance: f32) -> Stereo {
    render(&[SoundLayer { kind, level, pace, distance }], RATE * 6, 3)
}

fn rms(s: &Stereo) -> f32 {
    (s.left.iter().chain(&s.right).map(|v| v * v).sum::<f32>() / (2 * s.left.len()) as f32).sqrt()
}

/// How much of the sound is in the high tones.
fn brightness(s: &Stereo) -> f32 {
    let steps: f32 = s.left.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
    (steps / s.left.iter().map(|v| v * v).sum::<f32>()).sqrt()
}

#[test]
fn every_kind_sounds_and_follows_its_settings() {
    let check = |kind: SoundKind| {
        let s = one(kind, 0.5, 0.5, 0.3);
        assert_eq!((s.left.len(), s.right.len()), (RATE * 6, RATE * 6));
        assert!(s.left.iter().chain(&s.right).all(|v| v.is_finite()), "{kind:?} has broken samples");
        assert!(rms(&s) > 0.002, "{kind:?} is silent: {}", rms(&s));
        assert!(s.peak() <= 0.9, "{kind:?} is too loud: {}", s.peak());
        let mean = s.left.iter().sum::<f32>() / s.left.len() as f32;
        assert!(mean.abs() < 0.01, "{kind:?} is off centre: {mean}");
        assert_eq!(s, one(kind, 0.5, 0.5, 0.3), "{kind:?} is not repeatable");
        assert!(rms(&one(kind, 0.9, 0.5, 0.3)) > 1.5 * rms(&one(kind, 0.15, 0.5, 0.3)), "{kind:?} does not get louder");
        let (close, away) = (one(kind, 0.5, 0.5, 0.0), one(kind, 0.5, 0.5, 1.0));
        assert!(rms(&away) < rms(&close), "{kind:?} is not quieter far away");
        assert!(brightness(&away) < brightness(&close), "{kind:?} is not duller far away");
    };
    // Four threads.
    std::thread::scope(|s| {
        for part in SoundKind::ALL.chunks(5) {
            s.spawn(move || part.iter().for_each(|k| check(*k)));
        }
    });
}

#[test]
fn many_layers_stay_below_the_limit() {
    let all: Vec<SoundLayer> = SoundKind::ALL.iter().map(|k| SoundLayer { kind: *k, level: 1.0, pace: 1.0, distance: 0.0 }).collect();
    assert!(render(&all, RATE * 4, 1).peak() <= 0.891);
    assert!(render(&all, 0, 1).left.is_empty());
    render(&all, 100, 1);
}

#[test]
fn descriptions_are_understood_in_both_languages() {
    let kinds = |t: &str| understand(t).iter().map(|l| l.kind).collect::<Vec<_>>();
    assert_eq!(kinds("şiddetli yağmur ve uzakta gök gürültüsü"), [SoundKind::Rain, SoundKind::Thunder]);
    assert_eq!(kinds("heavy rain and distant thunder"), [SoundKind::Rain, SoundKind::Thunder]);
    assert_eq!(kinds("yağmur var ama rüzgar yok"), [SoundKind::Rain]);
    assert!(kinds("a red apple on a wooden table").is_empty());
    assert!(kinds("").is_empty());
    let rain = |t: &str| understand(t)[0].level;
    assert!(rain("hafif yağmur") + 0.3 < rain("şiddetli yağmur"));
}

#[test]
fn wav_files_have_the_right_size() {
    let mut out = Vec::new();
    write_wav(&mut out, &Stereo::silent(100)).unwrap();
    assert_eq!(out.len(), 44 + 400);
    assert_eq!((&out[..4], &out[8..16], &out[36..40]), (&b"RIFF"[..], &b"WAVEfmt "[..], &b"data"[..]));
}
