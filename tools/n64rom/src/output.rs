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

pub fn pair(elf_path: &Path, elf: &[u8], rom_path: &Path, rom: &[u8]) -> Result<(), String> {
    if elf_path == rom_path {
        return Err("ROM and ELF paths must be different".into());
    }

    // NOTE: Stage each file beside its destination so the final rename stays on the same filesystem.
    let elf_stage = Scratch::create_in(
        elf_path
            .parent()
            .ok_or("ELF output needs a parent directory")?,
    )?;
    let rom_stage = Scratch::create_in(
        rom_path
            .parent()
            .ok_or("ROM output needs a parent directory")?,
    )?;
    let new_elf = elf_stage.0.join("new");
    let new_rom = rom_stage.0.join("new");
    let saved_elf = elf_stage.0.join("previous");
    fs::write(&new_elf, elf).map_err(|e| format!("{}: {e}", elf_path.display()))?;
    fs::write(&new_rom, rom).map_err(|e| format!("{}: {e}", rom_path.display()))?;

    let had_elf = match fs::hard_link(elf_path, &saved_elf) {
        Ok(()) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(format!("could not save {}: {e}", elf_path.display())),
    };
    fs::rename(new_elf, elf_path).map_err(|e| format!("{}: {e}", elf_path.display()))?;
    if let Err(error) = fs::rename(new_rom, rom_path) {
        let rollback = if had_elf {
            fs::rename(&saved_elf, elf_path)
        } else {
            fs::remove_file(elf_path)
        };
        if let Err(restore_error) = rollback {
            // IMPORTANT: Do not let Scratch delete the recovery copy if rollback fails.
            std::mem::forget(elf_stage);
            return Err(format!(
                "{}: {error}; could not restore {}: {restore_error}; recovery path: {}",
                rom_path.display(),
                elf_path.display(),
                saved_elf.display()
            ));
        }
        return Err(format!("{}: {error}", rom_path.display()));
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
    fn restores_previous_elf_when_rom_cannot_be_replaced() {
        let tmp = Scratch::create_in(&std::env::temp_dir()).unwrap();
        let elf = tmp.0.join("demo.out");
        let rom = tmp.0.join("demo.n64");
        fs::write(&elf, b"old ELF").unwrap();
        fs::create_dir(&rom).unwrap();
        assert!(pair(&elf, b"new ELF", &rom, b"new ROM").is_err());
        assert_eq!(fs::read(&elf).unwrap(), b"old ELF");
        assert!(rom.is_dir());
    }
}
