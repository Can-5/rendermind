use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use engine::Compiled;
use rmsf::FrameRate;

use crate::{RenderError, tail};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Mp4,
    WebM,
    /// A folder of PNG files.
    Images,
}

impl Format {
    pub fn of(output: &Path) -> Result<Self, RenderError> {
        match output.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
            Some("mp4") => Ok(Self::Mp4),
            Some("webm") => Ok(Self::WebM),
            None if output.exists() => Err(RenderError::OutputExists(output.into())),
            None => Ok(Self::Images),
            Some(other) => Err(RenderError::Encoder(format!("\".{other}\" is not supported; use .mp4, .webm, or a new folder name for PNG images"))),
        }
    }

    fn encoders(self) -> &'static [Codec] {
        match self {
            Self::Mp4 => &[
                Codec { name: "libx264", options: &["-crf", "16", "-preset", "medium"], by_bitrate: false },
                Codec { name: "h264_nvenc", options: &["-preset", "p6", "-rc", "vbr", "-cq", "19", "-b:v", "0"], by_bitrate: false },
                Codec { name: "h264_videotoolbox", options: &[], by_bitrate: true },
                Codec { name: "libopenh264", options: &[], by_bitrate: true },
            ],
            Self::WebM => &[
                Codec { name: "libsvtav1", options: &["-crf", "24", "-preset", "7"], by_bitrate: false },
                Codec { name: "libvpx-vp9", options: &["-crf", "22", "-b:v", "0", "-row-mt", "1"], by_bitrate: false },
            ],
            Self::Images => &[Codec { name: "png", options: &[], by_bitrate: false }],
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Codec {
    pub name: &'static str,
    options: &'static [&'static str],
    by_bitrate: bool,
}

/// The best encoder that works here. Being listed by FFmpeg is not enough: hardware ones fail without the hardware.
pub fn find_encoder(format: Format) -> Result<Codec, RenderError> {
    for codec in format.encoders() {
        let run = Command::new("ffmpeg")
            .args(["-v", "error", "-f", "lavfi", "-i", "color=s=320x240:d=0.2", "-pix_fmt", if format == Format::Images { "rgb24" } else { "yuv420p" }])
            .args(["-c:v", codec.name])
            .args(codec.options)
            .args(["-f", "null", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        match run {
            Ok(s) if s.success() => return Ok(*codec),
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(RenderError::Encoder("ffmpeg is not installed".into())),
            Err(e) => return Err(e.into()),
        }
    }
    let names: Vec<_> = format.encoders().iter().map(|c| c.name).collect();
    Err(RenderError::Encoder(format!("this FFmpeg has no working encoder for the format; it needs one of {}", names.join(", "))))
}

/// Writes to a file beside the output and gives it the final name at the end. Dropped before that, it cleans up.
pub(crate) struct Encoder {
    child: Child,
    partial: PathBuf,
    output: PathBuf,
    log: PathBuf,
    done: bool,
}

impl Encoder {
    pub fn start(codec: Codec, format: Format, compiled: &Compiled, rate: FrameRate, audio: Option<&Path>, output: &Path, temp: &Path) -> Result<Self, RenderError> {
        let name = output.file_name().ok_or_else(|| RenderError::Encoder("the output has no file name".into()))?.to_string_lossy();
        let partial = output.with_file_name(match format {
            Format::Images => format!("{name}.partial"),
            Format::Mp4 => format!("{name}.partial.mp4"),
            Format::WebM => format!("{name}.partial.webm"),
        });
        let log = temp.join("ffmpeg.log");
        let mut c = Command::new("ffmpeg");
        c.args(["-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{}x{}", compiled.width, compiled.height)]);
        c.args(["-r", &format!("{}/{}", rate.num, rate.den), "-i", "-"]);
        if let (Some(audio), Format::Mp4 | Format::WebM) = (audio, format) {
            let codec = if format == Format::Mp4 { "aac" } else { "libopus" };
            c.arg("-i").arg(audio).args(["-map", "0:v", "-map", "1:a", "-c:a", codec, "-b:a", "192k"]);
        }
        c.args(["-c:v", codec.name]).args(codec.options);
        if codec.by_bitrate {
            let fps = u64::from(rate.num) / u64::from(rate.den).max(1);
            c.args(["-b:v", &(u64::from(compiled.width) * u64::from(compiled.height) * fps / 4).to_string()]);
        }
        if format == Format::Images {
            fs::create_dir_all(&partial)?;
            if let Some(audio) = audio {
                fs::copy(audio, partial.join("audio.wav"))?;
            }
            c.args(["-pix_fmt", "rgb24", "-start_number", "0"]).arg(partial.join("%06d.png"));
        } else {
            c.args(["-vf", "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv"]);
            if format == Format::Mp4 {
                c.args(["-movflags", "+faststart"]);
            }
            c.arg(&partial);
        }
        c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(File::create(&log)?);
        // Ctrl+C must reach RenderMind only, which then stops FFmpeg itself.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut c, 0);
        Ok(Self { child: c.spawn()?, partial, output: output.into(), log, done: false })
    }

    pub fn write(&mut self, frame: &[u8]) -> Result<(), RenderError> {
        let pipe = self.child.stdin.as_mut().ok_or_else(|| RenderError::Encoder("already closed".into()))?;
        pipe.write_all(frame).map_err(|e| RenderError::Encoder(format!("{e}\n  {}", tail(&self.log))))
    }

    pub fn finish(mut self) -> Result<(), RenderError> {
        drop(self.child.stdin.take());
        if !self.child.wait()?.success() {
            return Err(RenderError::Encoder(tail(&self.log)));
        }
        fs::rename(&self.partial, &self.output)?;
        self.done = true;
        Ok(())
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        if !self.done {
            let _ = self.child.kill();
            let _ = self.child.wait();
            let _ = if self.partial.is_dir() { fs::remove_dir_all(&self.partial) } else { fs::remove_file(&self.partial) };
        }
    }
}
