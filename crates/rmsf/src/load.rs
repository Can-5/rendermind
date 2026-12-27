use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::model::Scene;
use crate::validate::{Issue, validate};

pub const SCENE_FILE: &str = "scene.rmsf.json";
/// The newest version this build reads and the one it writes.
pub(crate) const VERSION: (u32, u32) = (1, 1);
const MAX_SCENE_BYTES: u64 = 64 << 20;
const MAX_ASSET_BYTES: u64 = 1 << 30;

#[derive(Debug)]
pub enum LoadError {
    Io(PathBuf, io::Error),
    TooLarge(PathBuf),
    Json(serde_json::Error),
    NotRmsf,
    BadVersion(String),
    /// Made by a newer RenderMind.
    Newer(String),
    Invalid(Vec<Issue>),
    /// The file's content does not match its name.
    AssetChanged(String),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(p, e) => write!(f, "{}: {e}", p.display()),
            Self::TooLarge(p) => write!(f, "{}: file is too large", p.display()),
            Self::Json(e) => write!(f, "scene file: {e}"),
            Self::NotRmsf => write!(f, "not an RMSF scene: \"format\" must be \"rmsf\""),
            Self::BadVersion(v) => write!(f, "\"{v}\" is not a version; expected \"major.minor\""),
            Self::Newer(v) => write!(f, "the scene uses RMSF {v}, this program reads up to {}.{}; update RenderMind", VERSION.0, VERSION.1),
            Self::Invalid(list) => {
                write!(f, "the scene has {} problem(s)", list.len())?;
                list.iter().try_for_each(|i| write!(f, "\n  {i}"))
            }
            Self::AssetChanged(a) => write!(f, "asset {a}: the content does not match the file name"),
        }
    }
}

impl std::error::Error for LoadError {}

/// Reads and checks a scene. Files from a newer format version are refused, never read in part.
pub fn from_json(text: &str) -> Result<Scene, LoadError> {
    #[derive(Deserialize)]
    struct Head {
        #[serde(default)]
        format: String,
        #[serde(default)]
        version: String,
    }
    let head: Head = serde_json::from_str(text).map_err(LoadError::Json)?;
    if head.format != "rmsf" {
        return Err(LoadError::NotRmsf);
    }
    let version = head.version.split_once('.').and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?)));
    match version {
        None | Some((0, _)) => return Err(LoadError::BadVersion(head.version)),
        Some(v) if v > VERSION => return Err(LoadError::Newer(head.version)),
        // Minor versions only add optional fields. A future major version adds its migration step here.
        Some(_) => {}
    }
    let scene: Scene = serde_json::from_str(text).map_err(LoadError::Json)?;
    let issues = validate(&scene);
    if issues.is_empty() { Ok(scene) } else { Err(LoadError::Invalid(issues)) }
}

pub fn to_json(scene: &Scene) -> String {
    let mut current = scene.clone();
    current.version = format!("{}.{}", VERSION.0, VERSION.1);
    // Scenes hold only strings, numbers and lists, so this cannot fail.
    serde_json::to_string_pretty(&current).expect("a scene is always valid JSON")
}

/// The name a file gets in the assets folder.
pub fn asset_name(content: &[u8], extension: &str) -> String {
    let hash = Sha256::digest(content);
    let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    format!("{hex}.{extension}")
}

/// A project folder: the scene file and an `assets` folder.
#[derive(Debug, Clone)]
pub struct Project {
    pub folder: PathBuf,
    pub scene: Scene,
}

impl Project {
    /// `path` is the project folder or its scene file.
    pub fn open(path: &Path) -> Result<Self, LoadError> {
        let file = if path.is_dir() { path.join(SCENE_FILE) } else { path.to_path_buf() };
        let text = String::from_utf8(read(&file, MAX_SCENE_BYTES)?).map_err(|e| LoadError::Io(file.clone(), io::Error::new(io::ErrorKind::InvalidData, e)))?;
        let project = Self { folder: file.parent().unwrap_or(Path::new(".")).to_path_buf(), scene: from_json(&text)? };
        for a in project.scene.assets.values() {
            let extension = a.file.rsplit('.').next().unwrap_or_default();
            if asset_name(&read(&project.asset_path(&a.file), MAX_ASSET_BYTES)?, extension) != a.file {
                return Err(LoadError::AssetChanged(a.file.clone()));
            }
        }
        Ok(project)
    }

    pub fn asset_path(&self, file: &str) -> PathBuf {
        self.folder.join("assets").join(file)
    }
}

fn read(path: &Path, limit: u64) -> Result<Vec<u8>, LoadError> {
    let fail = |e| LoadError::Io(path.to_path_buf(), e);
    if fs::metadata(path).map_err(fail)?.len() > limit {
        return Err(LoadError::TooLarge(path.to_path_buf()));
    }
    fs::read(path).map_err(fail)
}
