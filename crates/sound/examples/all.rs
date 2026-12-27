//! Writes one WAV for every kind of sound. Usage: cargo run --release -p sound --example all <folder>

use std::fs::{self, File};
use std::io::BufWriter;
use std::path::PathBuf;

use rmsf::{SoundKind, SoundLayer};

fn main() -> std::io::Result<()> {
    let folder = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "sounds".into()));
    fs::create_dir_all(&folder)?;
    for kind in SoundKind::ALL {
        let s = sound::render(&[SoundLayer { kind, level: 0.6, pace: 0.5, distance: 0.2 }], sound::RATE * 10, 1);
        sound::write_wav(&mut BufWriter::new(File::create(folder.join(format!("{}.wav", kind.name())))?), &s)?;
    }
    Ok(())
}
