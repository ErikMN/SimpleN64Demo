// Owns a temporary directory for linker files or staged outputs.
// Removes the directory when work finishes unless it holds a backup the user must recover.

use std::fs;
use std::path::{Path, PathBuf};

pub struct Scratch {
    path: PathBuf,
    keep: bool,
}

impl Scratch {
    pub fn create_in(parent: &Path) -> Result<Self, String> {
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let path = parent.join(format!(".n64rom-{}-{time}", std::process::id()));
        fs::create_dir(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self { path, keep: false })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    // Leave the directory on disk when it contains a backup we could not restore.
    pub fn keep(mut self) {
        self.keep = true;
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
