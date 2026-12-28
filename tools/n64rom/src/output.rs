// Keeps build outputs from replacing inputs and stages new files before installing them.
// Restores the previous files if replacing a later output fails.

use std::fs;
use std::path::{Path, PathBuf};

use crate::rom::Scratch;

pub fn destination(path: &Path) -> Result<PathBuf, String> {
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
    replace(staged)
}

struct Stage<'a> {
    path: &'a Path,
    scratch: Scratch,
    had_previous: bool,
}

impl<'a> Stage<'a> {
    fn new(path: &'a Path, data: &[u8]) -> Result<Self, String> {
        // Stage beside the destination so each rename stays on the same filesystem.
        let scratch = Scratch::create_in(path.parent().ok_or("output needs a parent directory")?)?;
        fs::write(scratch.0.join("new"), data).map_err(|e| format!("{}: {e}", path.display()))?;
        let had_previous = match fs::hard_link(path, scratch.0.join("previous")) {
            Ok(()) => true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => return Err(format!("could not save {}: {e}", path.display())),
        };
        Ok(Self {
            path,
            scratch,
            had_previous,
        })
    }

    fn restore(self) -> Result<(), String> {
        let saved = self.scratch.0.join("previous");
        let result = if self.had_previous {
            fs::rename(&saved, self.path)
        } else {
            fs::remove_file(self.path)
        };
        if let Err(error) = result {
            if self.had_previous {
                // Keep the recovery copy if its rename failed.
                std::mem::forget(self.scratch);
                return Err(format!(
                    "could not restore {}: {error}; recovery path: {}",
                    self.path.display(),
                    saved.display()
                ));
            }
            return Err(format!("could not remove {}: {error}", self.path.display()));
        }
        Ok(())
    }
}

fn replace(mut staged: Vec<Stage<'_>>) -> Result<(), String> {
    for (index, file) in staged.iter().enumerate() {
        if let Err(error) = fs::rename(file.scratch.0.join("new"), file.path) {
            let mut message = format!("{}: {error}", file.path.display());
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
            destination(&tmp.0.join("demo.out")).unwrap(),
            destination(&tmp.0.join("./demo.out")).unwrap()
        );
    }

    #[test]
    fn restores_old_outputs_and_removes_new_ones_if_publish_fails() {
        let tmp = Scratch::create_in(&std::env::temp_dir()).unwrap();
        let first = tmp.0.join("first");
        let second = tmp.0.join("second");
        let rom = tmp.0.join("demo.n64");
        fs::write(&first, b"old ELF").unwrap();
        fs::write(&rom, b"old ROM").unwrap();
        let stages = vec![
            Stage::new(&first, b"new ELF").unwrap(),
            Stage::new(&second, b"other ELF").unwrap(),
            Stage::new(&rom, b"new ROM").unwrap(),
        ];
        fs::remove_file(stages[2].scratch.0.join("new")).unwrap();
        assert!(replace(stages).is_err());
        assert_eq!(fs::read(first).unwrap(), b"old ELF");
        assert!(!second.exists());
        assert_eq!(fs::read(rom).unwrap(), b"old ROM");
    }
}
