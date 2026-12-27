//! Sound from words. A small trained network reads the text and picks layers; a synthesiser plays them.
//! No recordings are used anywhere.

mod dsp;
pub mod net;
mod synth;
mod wav;

use std::sync::LazyLock;

use rmsf::{Scene, SoundKind, SoundLayer, TICKS_PER_SECOND};

pub use synth::{RATE, Stereo, render};
pub use wav::write_wav;

static MODEL: LazyLock<net::Net> = LazyLock::new(|| net::Net::from_bytes(include_bytes!("model.bin")).expect("the built-in model is intact"));

/// The layers a description asks for, in Turkish or English. Empty if it names no sound the model knows.
pub fn understand(text: &str) -> Vec<SoundLayer> {
    layers(&MODEL, text)
}

/// As `understand`, with a given network. Used in training.
pub fn layers(net: &net::Net, text: &str) -> Vec<SoundLayer> {
    let out = net.run(&net::tokens(text));
    let kinds = SoundKind::ALL.iter().zip(&out);
    kinds.filter(|(_, o)| o.presence > 0.5).map(|(kind, o)| SoundLayer { kind: *kind, level: o.level, pace: o.pace, distance: o.distance }).collect()
}

/// All sound of a scene, exactly as long as the scene. None if it has none.
pub fn mix(scene: &Scene) -> Option<Stereo> {
    if scene.audio.is_empty() {
        return None;
    }
    let samples = |ticks: u64| (ticks as u128 * RATE as u128 / TICKS_PER_SECOND as u128) as usize;
    let mut out = Stereo::silent(samples(scene.duration));
    for clip in &scene.audio {
        let sound = render(&clip.layers, samples(clip.duration), clip.seed);
        out.add(&sound, samples(clip.start), 10f32.powf(clip.gain_db / 20.0));
    }
    out.limit();
    Some(out)
}
