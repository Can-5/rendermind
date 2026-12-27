//! The line between RenderMind and the programs that draw. Nothing on the other side of it knows where a scene came from.

mod godot;
mod profile;
mod rendermind;

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

pub use godot::GodotAdapter;
pub use profile::{Profile, Quality};
pub use rendermind::RenderMindEngineAdapter;
use rmsf::{LoadError, Project};

/// Something a scene or profile asks for that an engine cannot do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsupported(pub String);

impl fmt::Display for Unsupported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A scene in the form one engine reads.
#[derive(Debug, Clone)]
pub struct Compiled {
    pub job: PathBuf,
    pub width: u32,
    pub height: u32,
    pub frames: u64,
    /// Images the engine sends for each frame. The receiver blends them into motion blur.
    pub samples: u32,
}

#[derive(Debug)]
pub enum EngineError {
    Io(io::Error),
    Load(LoadError),
    Unsupported(Vec<Unsupported>),
    RuntimeMissing(PathBuf),
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::Load(e) => write!(f, "{e}"),
            Self::Unsupported(list) => {
                f.write_str("this engine cannot render the scene as asked:")?;
                list.iter().try_for_each(|u| write!(f, "\n  {u}"))
            }
            Self::RuntimeMissing(p) => write!(f, "the renderer is not at {}", p.display()),
        }
    }
}

impl std::error::Error for EngineError {}

impl From<io::Error> for EngineError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

pub trait EngineAdapter {
    fn name(&self) -> &'static str;

    /// The qualities this engine can deliver.
    fn qualities(&self) -> &'static [Quality];

    /// Everything that would be missing or wrong in the result. Empty means nothing is lost.
    fn check(&self, project: &Project, quality: Quality) -> Vec<Unsupported>;

    /// Writes what the engine needs into `folder`.
    fn compile(&self, project: &Project, quality: Quality, folder: &Path) -> Result<Compiled, EngineError>;

    /// The process that renders a compiled scene. It connects to `RM_PORT` on this machine, sends
    /// `RM1 <RM_TOKEN> <width> <height>\n`, then every image as RGBA bytes, then one line of statistics.
    fn command(&self, compiled: &Compiled) -> Result<Command, EngineError>;
}
