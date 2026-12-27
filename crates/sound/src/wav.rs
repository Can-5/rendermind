use std::io::{self, Write};

use crate::synth::{RATE, Stereo};

/// 16-bit stereo WAV.
pub fn write_wav(out: &mut impl Write, sound: &Stereo) -> io::Result<()> {
    let bytes = u32::try_from(sound.left.len() * 4).ok().filter(|b| *b < u32::MAX - 36).ok_or_else(|| io::Error::other("too long for a WAV file"))?;
    let rate = RATE as u32;
    out.write_all(b"RIFF")?;
    out.write_all(&(36 + bytes).to_le_bytes())?;
    out.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x02\0")?;
    out.write_all(&rate.to_le_bytes())?;
    out.write_all(&(rate * 4).to_le_bytes())?;
    out.write_all(b"\x04\0\x10\0data")?;
    out.write_all(&bytes.to_le_bytes())?;
    for (l, r) in sound.left.iter().zip(&sound.right) {
        for v in [l, r] {
            out.write_all(&((v.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes())?;
        }
    }
    Ok(())
}
