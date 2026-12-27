use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// A private folder that is removed when it goes out of scope.
pub(crate) struct TempFolder(PathBuf);

impl TempFolder {
    pub fn new() -> io::Result<Self> {
        let path = std::env::temp_dir().join(format!("rendermind-{}", random_hex()?));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&path)?;
        Ok(Self(path))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn random_hex() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
