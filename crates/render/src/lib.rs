//! Runs a renderer as its own process, takes its images and has FFmpeg turn them into a video.

mod blend;
mod encoder;
mod temp;
mod worker;

use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub use encoder::{Format, find_encoder};
use engine::{EngineAdapter, EngineError, Quality};
use rmsf::Project;
pub use worker::{Display, find_program};

use crate::blend::Blender;
use crate::encoder::Encoder;
use crate::temp::TempFolder;
use crate::worker::Worker;

#[derive(Debug)]
pub enum RenderError {
    Io(io::Error),
    Engine(EngineError),
    /// The render process ended, hung or sent something else than images.
    Worker(String),
    Encoder(String),
    OutputExists(PathBuf),
    Cancelled,
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::Engine(e) => write!(f, "{e}"),
            Self::Worker(e) => write!(f, "the renderer failed: {e}"),
            Self::Encoder(e) => write!(f, "FFmpeg failed: {e}"),
            Self::OutputExists(p) => write!(f, "{} already exists", p.display()),
            Self::Cancelled => f.write_str("cancelled"),
        }
    }
}

impl std::error::Error for RenderError {}

impl From<io::Error> for RenderError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<EngineError> for RenderError {
    fn from(e: EngineError) -> Self {
        Self::Engine(e)
    }
}

pub struct Request<'a> {
    pub project: &'a Project,
    pub engine: &'a dyn EngineAdapter,
    pub quality: Quality,
    /// `.mp4`, `.webm`, or a folder name without an extension for PNG images.
    pub output: &'a Path,
    pub display: Display,
    /// Set to true to stop. No part of a file is left behind.
    pub cancel: &'a AtomicBool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    Starting { attempt: u32 },
    Frame { done: u64, total: u64 },
}

#[derive(Debug, Clone)]
pub struct Report {
    pub frames: u64,
    pub took: Duration,
    pub encoder: &'static str,
    pub gpu: String,
    pub video_memory: u64,
}

/// A renderer that hangs or dies is started again this often.
const ATTEMPTS: u32 = 3;

pub fn render(request: &Request, mut progress: impl FnMut(Progress)) -> Result<Report, RenderError> {
    let format = Format::of(request.output)?;
    let begun = Instant::now();
    let temp = TempFolder::new()?;
    let compiled = request.engine.compile(request.project, request.quality, temp.path())?;
    let codec = find_encoder(format)?;
    let audio = match sound::mix(&request.project.scene) {
        Some(sound) => {
            let file = temp.path().join("audio.wav");
            sound::write_wav(&mut BufWriter::new(File::create(&file)?), &sound)?;
            Some(file)
        }
        None => None,
    };
    let mut attempt = 1;
    loop {
        progress(Progress::Starting { attempt });
        let mut encoder = Encoder::start(codec, format, &compiled, request.project.scene.frame_rate, audio.as_deref(), request.output, temp.path())?;
        let result = Worker::start(request.engine.command(&compiled)?, request.display, temp.path()).and_then(|mut worker| {
            worker.connect(&compiled, request.cancel)?;
            let mut blender = Blender::new(&compiled);
            for frame in 0..compiled.frames {
                let image = blender.frame(|buffer| worker.image(buffer, request.cancel))?;
                encoder.write(image)?;
                progress(Progress::Frame { done: frame + 1, total: compiled.frames });
            }
            worker.finish()
        });
        match result {
            Ok(stats) => {
                encoder.finish()?;
                let text = |k: &str| stats[k].as_str().unwrap_or("unknown").to_owned();
                return Ok(Report {
                    frames: compiled.frames,
                    took: begun.elapsed(),
                    encoder: codec.name,
                    gpu: text("gpu"),
                    video_memory: stats["video_memory"].as_f64().unwrap_or(0.0) as u64,
                });
            }
            // Dropping the encoder removes its unfinished file.
            Err(RenderError::Worker(_)) if attempt < ATTEMPTS && !request.cancel.load(Ordering::Relaxed) => attempt += 1,
            Err(e) => return Err(e),
        }
    }
}

/// The end of a log file, for error messages.
fn tail(log: &Path) -> String {
    let bytes = fs::read(log).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(6)..].join("\n  ")
}
