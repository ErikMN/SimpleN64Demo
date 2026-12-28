// Keeps build outputs from replacing inputs and stages new files before installing them.
// Restores the previous files if replacing a later output fails.

use std::fs;
use std::path::{Path, PathBuf};

use crate::scratch::Scratch;

pub fn destination(path: &Path) -> Result<PathBuf, String> {
    // Path::file_name ignores trailing separators and ".". Check the original
    // spelling first so a directory-only path cannot replace a regular file.
    let bytes = path.as_os_str().as_encoded_bytes();
    let is_separator = |byte: &u8| std::path::is_separator(char::from(*byte));
    let ends_in_separator = bytes.last().is_some_and(is_separator);
    let ends_in_dot = bytes
        .strip_suffix(b".")
        .is_some_and(|parent| parent.is_empty() || parent.last().is_some_and(is_separator));
    if ends_in_separator || ends_in_dot {
        return Err(format!("invalid output path: {}", path.display()));
    }

    let file_name = path
        .file_name()
        .ok_or_else(|| format!("invalid output path: {}", path.display()))?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let path = fs::canonicalize(parent)
        .map_err(|e| format!("{}: {e}", parent.display()))?
        .join(file_name);
    match fs::symlink_metadata(&path) {
        Ok(info) if !info.is_file() => {
            Err(format!("{}: output must be a regular file", path.display()))
        }
        Ok(_) => Ok(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(path),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

pub fn protect_input(input: &Path, outputs: &[&Path]) -> Result<(), String> {
    // Outputs already have canonical parents. Follow input symlinks so an
    // output spelling the target directly cannot replace a symlinked input.
    if let Ok(path) = fs::canonicalize(input)
        && outputs.iter().any(|output| **output == path)
    {
        return Err(format!("output would overwrite input {}", input.display()));
    }
    Ok(())
}

pub fn pair(elf_path: &Path, elf: &[u8], rom_path: &Path, rom: &[u8]) -> Result<(), String> {
    publish(&[(elf_path, elf), (rom_path, rom)])
}

pub fn publish(outputs: &[(&Path, &[u8])]) -> Result<(), String> {
    let mut paths = std::collections::HashSet::new();
    let staged = outputs
        .iter()
        .map(|&(path, data)| {
            if !paths.insert(path) {
                return Err(format!("duplicate output path: {}", path.display()));
            }
            Stage::new(path, data)
        })
        .collect::<Result<Vec<_>, _>>()?;
    install_staged(staged)
}

struct Stage<'a> {
    destination: &'a Path,
    scratch: Scratch,
    staged_file: PathBuf,
    backup: Option<PathBuf>,
}

impl<'a> Stage<'a> {
    fn new(destination: &'a Path, data: &[u8]) -> Result<Self, String> {
        // Stage beside the destination so each rename stays on the same filesystem.
        let parent = destination
            .parent()
            .ok_or("output needs a parent directory")?;
        let scratch = Scratch::create_in(parent)?;
        let staged_file = scratch.path().join("new");
        fs::write(&staged_file, data).map_err(|e| format!("{}: {e}", destination.display()))?;

        let backup_path = scratch.path().join("previous");
        let backup = match fs::hard_link(destination, &backup_path) {
            Ok(()) => Some(backup_path),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("could not save {}: {e}", destination.display())),
        };
        Ok(Self {
            destination,
            scratch,
            staged_file,
            backup,
        })
    }

    fn install(&self) -> std::io::Result<()> {
        fs::rename(&self.staged_file, self.destination)
    }

    fn restore(self) -> Result<(), String> {
        let Some(backup) = self.backup else {
            // This output did not exist before the build.
            return fs::remove_file(self.destination).map_err(|error| {
                format!("could not remove {}: {error}", self.destination.display())
            });
        };

        if let Err(error) = fs::rename(&backup, self.destination) {
            self.scratch.keep();
            return Err(format!(
                "could not restore {}: {error}; recovery path: {}",
                self.destination.display(),
                backup.display()
            ));
        }
        Ok(())
    }
}

fn install_staged(mut staged: Vec<Stage<'_>>) -> Result<(), String> {
    for (index, file) in staged.iter().enumerate() {
        if let Err(error) = file.install() {
            let mut message = format!("{}: {error}", file.destination.display());
            // Only the outputs before this one were installed. Undo them in reverse order.
            for installed in staged.drain(..index).rev() {
                if let Err(error) = installed.restore() {
                    message.push_str("; ");
                    message.push_str(&error);
                }
            }
            return Err(message);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_relative_aliases_to_the_same_output() {
        let tmp = Scratch::create_in(&std::env::temp_dir()).unwrap();
        assert_eq!(
            destination(&tmp.path().join("demo.out")).unwrap(),
            destination(&tmp.path().join("./demo.out")).unwrap()
        );
    }

    #[test]
    fn restores_old_outputs_and_removes_new_ones_if_publish_fails() {
        let tmp = Scratch::create_in(&std::env::temp_dir()).unwrap();
        let first = tmp.path().join("first");
        let second = tmp.path().join("second");
        let rom = tmp.path().join("demo.n64");
        fs::write(&first, b"old ELF").unwrap();
        fs::write(&rom, b"old ROM").unwrap();
        let stages = vec![
            Stage::new(&first, b"new ELF").unwrap(),
            Stage::new(&second, b"other ELF").unwrap(),
            Stage::new(&rom, b"new ROM").unwrap(),
        ];
        fs::remove_file(&stages[2].staged_file).unwrap();
        assert!(install_staged(stages).is_err());
        assert_eq!(fs::read(first).unwrap(), b"old ELF");
        assert!(!second.exists());
        assert_eq!(fs::read(rom).unwrap(), b"old ROM");
    }

    #[test]
    fn keeps_the_backup_when_the_destination_cannot_be_restored() {
        let tmp = Scratch::create_in(&std::env::temp_dir()).unwrap();
        let destination = tmp.path().join("demo.out");
        fs::write(&destination, b"old ELF").unwrap();
        let staged = Stage::new(&destination, b"new ELF").unwrap();
        let backup = staged.backup.clone().unwrap();
        staged.install().unwrap();

        // A file cannot be renamed over a directory.
        fs::remove_file(&destination).unwrap();
        fs::create_dir(&destination).unwrap();
        let error = staged.restore().unwrap_err();

        assert!(error.ends_with(&format!("recovery path: {}", backup.display())));
        assert_eq!(fs::read(backup).unwrap(), b"old ELF");
    }
}
