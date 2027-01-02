// Builds a ROM and its debugger ELF from a spec using the MIPS tools.
// Runs the assembler, linker and objcopy, then writes the boot data and header checksums.
// Also updates checksums in an existing ROM without relinking it.

mod waves;

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{elf, output, scratch::Scratch, spec};
use spec::linker::StartupPlacement;

pub const CODE_START: usize = 0x1000;
const IPL3_START: usize = 0x40;
const CHECKSUM_END: usize = CODE_START + 0x100000;
// MAKEMASK 2.02 pads short files to eight bytes past the checksum region.
const MAKEMASK_MIN_SIZE: usize = CHECKSUM_END + 8;
pub(crate) const MAX_SIZE: usize = 64 * 1024 * 1024;
// MILD measures cartridge capacity in units of 2^20 bits.
const BYTES_PER_MEGABIT: usize = 128 * 1024;

pub fn build(args: &[OsString], legacy: bool) -> Result<(), String> {
    let BuildOptions {
        spec_file,
        rom_file,
        elf_file,
        minimum_rom_bytes,
        print_linker_map,
        overlap,
        cpp,
    } = parse_build_options(args, legacy)?;

    let boot = boot_path()?;
    output::protect_input(&spec_file, &[&rom_file])?;
    if let Some(path) = &elf_file {
        output::protect_input(&spec_file, &[path])?;
    }

    let source = crate::preprocess(cpp, spec_file.as_os_str())?;
    let label = spec_file.to_string_lossy();
    let spec = spec::parse(&source, &label)?;
    let waves = spec::linker::waves(&spec).collect::<Result<Vec<_>, _>>()?;
    let Some(first) = waves.first() else {
        return Err(format!("{label}: ROM build needs at least one wave"));
    };
    let elf_file = match elf_file {
        Some(path) => path,
        None => waves::default_elf_destination(first.name)?,
    };
    if rom_file == elf_file {
        return Err("ROM and ELF paths must be different".into());
    }
    let scratch = Scratch::create_in(Path::new("."))?;
    let root = std::env::var("ROOT").ok();
    let tools = LinkTools {
        directory: scratch.path(),
        root: root.as_deref(),
        startup: StartupPlacement::Compact,
        quiet: false,
    };
    let wave_elfs = if waves.len() > 1 {
        waves::elf_destinations(&waves, &elf_file, &rom_file)?
    } else {
        Vec::new()
    };
    // Include the per-wave ELF names so they cannot overwrite a build input either.
    let all_outputs: Vec<_> = [rom_file.as_path(), elf_file.as_path()]
        .into_iter()
        .chain(wave_elfs.iter().map(PathBuf::as_path))
        .collect();
    output::protect_input(&spec_file, &all_outputs)?;
    output::protect_input(&boot, &all_outputs)?;
    for path in spec::included_files(&source) {
        output::protect_input(Path::new(path.as_ref()), &all_outputs)?;
    }
    for input in waves
        .iter()
        .flat_map(|wave| wave.input_paths(root.as_deref()))
    {
        output::protect_input(Path::new(&input?), &all_outputs)?;
    }
    match waves.as_slice() {
        [wave] => {
            let linked = tools.link_single(wave, print_linker_map, &overlap)?;
            let ipl3 = read_limited(&boot, CODE_START - IPL3_START)?;
            let payload = tools.payload_from_last_link(linked.has_raw)?;
            let rom = image(
                &ipl3,
                &payload,
                minimum_rom_bytes,
                elf::entry_address(&linked.elf)?,
            )?;
            output::pair(&elf_file, &linked.elf, &rom_file, &rom)
        }
        _ => waves::build(
            &tools,
            &waves,
            (&rom_file, &elf_file),
            &wave_elfs,
            minimum_rom_bytes,
            print_linker_map,
            &overlap,
        ),
    }
}

struct BuildOptions {
    spec_file: PathBuf,
    rom_file: PathBuf,
    elf_file: Option<PathBuf>,
    minimum_rom_bytes: usize,
    print_linker_map: bool,
    overlap: elf::RamOverlap,
    cpp: Command,
}

fn parse_build_options(args: &[OsString], legacy: bool) -> Result<BuildOptions, String> {
    let mut args = args.iter();
    let mut cpp = crate::spec_preprocessor();
    let (mut spec_file, mut rom_file, mut elf_file) = (None, None, None);
    let mut minimum_rom_bytes = 0;
    let mut print_linker_map = false;
    // KMC MILD reports a warning for overlays. New builds reject overlap unless requested.
    let mut overlap = if legacy {
        elf::RamOverlap::Warn
    } else {
        elf::RamOverlap::Reject
    };
    while let Some(arg) = args.next() {
        let next_value = |args: &mut std::slice::Iter<'_, std::ffi::OsString>| {
            args.next()
                .filter(|value| !value.is_empty() && !value.as_encoded_bytes().starts_with(b"-"))
                .cloned()
                .ok_or_else(|| format!("{arg:?} needs a value"))
        };
        match arg.to_str() {
            Some("-r") => rom_file = Some(PathBuf::from(next_value(&mut args)?)),
            Some("-e") => elf_file = Some(PathBuf::from(next_value(&mut args)?)),
            Some("-s") => minimum_rom_bytes = parse_rom_size(&next_value(&mut args)?)?,
            Some("-DD64") => return Err("64DD disk images are not supported (-DD64)".into()),
            // GNU ld already fails on unresolved symbols, as requested by MILD's -E.
            Some("-E") if legacy => {}
            // MILD 1.01 accepts -o for compatibility. Only -w silences overlap warnings.
            Some("-o") if legacy => {}
            Some("-w") if legacy => overlap = elf::RamOverlap::Ignore,
            Some(flag) if legacy && flag.len() > 2 && flag.starts_with("-r") => {
                rom_file = Some(PathBuf::from(&flag[2..]));
            }
            Some(flag) if legacy && flag.len() > 2 && flag.starts_with("-e") => {
                elf_file = Some(PathBuf::from(&flag[2..]));
            }
            Some(flag) if legacy && flag.len() > 2 && flag.starts_with("-s") => {
                minimum_rom_bytes = parse_rom_size(std::ffi::OsStr::new(&flag[2..]))?;
            }
            Some("-I" | "-D" | "-U") => {
                cpp.arg(arg).arg(next_value(&mut args)?);
            }
            Some("-m") => print_linker_map = true,
            Some("-o") => overlap = elf::RamOverlap::Ignore,
            _ if [b"-I", b"-D", b"-U"]
                .iter()
                .any(|prefix| arg.as_encoded_bytes().starts_with(*prefix)) =>
            {
                cpp.arg(arg);
            }
            _ if arg.as_encoded_bytes().starts_with(b"-") => {
                return Err(format!("unknown build option {arg:?}"));
            }
            _ if spec_file.is_none() => spec_file = Some(PathBuf::from(arg)),
            _ => return Err(format!("unexpected argument {arg:?}")),
        }
    }

    let spec_file = spec_file.ok_or("build needs a spec file")?;
    let rom_file = output::destination(
        &rom_file
            .or_else(|| legacy.then(|| "rom".into()))
            .ok_or("build needs -r <rom>")?,
    )?;
    let elf_file = match elf_file {
        Some(path) => Some(output::destination(&path)?),
        None if legacy => None,
        None => return Err("build needs -e <elf>".into()),
    };
    Ok(BuildOptions {
        spec_file,
        rom_file,
        elf_file,
        minimum_rom_bytes,
        print_linker_map,
        overlap,
        cpp,
    })
}

fn parse_rom_size(value: &std::ffi::OsStr) -> Result<usize, String> {
    value
        .to_str()
        .and_then(|value| value.parse::<usize>().ok())
        .and_then(|size| size.checked_mul(BYTES_PER_MEGABIT))
        .filter(|&bytes| bytes <= MAX_SIZE)
        .ok_or_else(|| "invalid ROM size in megabits".into())
}

#[derive(Clone, Copy)]
struct LinkTools<'a> {
    directory: &'a Path,
    root: Option<&'a str>,
    startup: StartupPlacement,
    quiet: bool,
}

struct LinkedWave {
    elf: Vec<u8>,
    has_raw: bool,
    startup_overlaps: bool,
}

impl LinkTools<'_> {
    fn link_single(
        &self,
        wave: &spec::linker::Wave<'_>,
        print_map: bool,
        overlap: &elf::RamOverlap,
    ) -> Result<LinkedWave, String> {
        if wave.has_startup_fallback() {
            // Measure actual allocated sections before choosing whether to move startup.
            let measured = self.link(wave, None, false, &elf::RamOverlap::Ignore)?;
            if measured.startup_overlaps {
                let candidate = LinkTools {
                    startup: StartupPlacement::Default,
                    quiet: true,
                    ..*self
                };
                if candidate
                    .link(wave, None, false, &elf::RamOverlap::Ignore)
                    .is_ok_and(|linked| !linked.startup_overlaps)
                {
                    return LinkTools {
                        quiet: false,
                        ..candidate
                    }
                    .link(wave, None, print_map, overlap);
                }
                // The fallback could not be used. Keep compact startup and apply the requested overlap policy.
            }
        }
        self.link(wave, None, print_map, overlap)
    }

    fn link(
        &self,
        wave: &spec::linker::Wave<'_>,
        rom: Option<&spec::linker::WaveRom<'_>>,
        print_map: bool,
        overlap: &elf::RamOverlap,
    ) -> Result<LinkedWave, String> {
        let startup = self.directory.join("startup.o");
        let script = self.directory.join("build.ld");
        let raw_object = self.directory.join("raw.o");
        let startup_name = startup.to_str().ok_or("startup path is not UTF-8")?;
        let raw_name = raw_object.to_str().ok_or("RAW object path is not UTF-8")?;
        let layout = spec::linker::emit_wave(
            wave,
            self.root,
            startup_name,
            raw_name,
            rom,
            self.startup,
            true,
        )?;
        write(&script, layout.script.as_bytes())?;
        if !startup.exists() {
            assemble(&self.directory.join("startup.s"), &startup, crate::STARTUP)?;
        }
        let has_raw = !layout.raw_assembly.is_empty();
        if has_raw {
            assemble(
                &self.directory.join("raw.s"),
                &raw_object,
                &layout.raw_assembly,
            )?;
        }
        let elf = self.directory.join("demo.elf");
        let mut linker = Command::new("mips64-elf-ld");
        if print_map {
            linker.arg("-M");
        }
        linker
            // RAM overlap is a spec policy. The generated script still checks ROM ranges.
            .args(["--fatal-warnings", "--no-check-sections", "-G", "0", "-T"])
            .arg(&script)
            .arg("-o")
            .arg(&elf);
        let has_provisional_symbols = rom
            .and_then(spec::linker::WaveRom::provisional_symbols)
            .is_some();
        run_wave_link(&mut linker, &elf, has_provisional_symbols, self.quiet)?;
        let elf = read_limited(&elf, 2 * MAX_SIZE)?;
        // IMPORTANT: ld can keep an unexpected section that objcopy would silently omit from the ROM.
        let startup_overlaps = elf::validate(&elf, &layout.sections, *overlap)?;
        Ok(LinkedWave {
            elf,
            has_raw,
            startup_overlaps,
        })
    }

    fn payload_from_last_link(&self, has_raw: bool) -> Result<Vec<u8>, String> {
        let payload = self.directory.join("payload.bin");
        let mut objcopy = Command::new("mips64-elf-objcopy");
        objcopy.args(["-O", "binary", "-j", ".startup", "-j", ".n64.*"]);
        if has_raw {
            // Include ROM-only sections in the flat binary, without changing the saved ELF.
            objcopy.args([
                "--set-section-flags",
                ".n64raw.*=alloc,load,data,contents",
                "-j",
                ".n64raw.*",
            ]);
        }
        run(objcopy.arg(self.directory.join("demo.elf")).arg(&payload))?;
        read_limited(&payload, MAX_SIZE - CODE_START)
    }
}

fn run_wave_link(
    linker: &mut Command,
    elf: &Path,
    has_provisional_symbols: bool,
    quiet: bool,
) -> Result<(), String> {
    // Quiet trials hide diagnostics for a placement we may discard. Only
    // provisional symbols let the linker keep an incomplete ELF.
    if !has_provisional_symbols && !quiet {
        return run(linker);
    }
    if has_provisional_symbols {
        // This link supplies section sizes and addresses only. The final link is
        // strict and must not extract bytes from this temporary ELF.
        match fs::remove_file(elf) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("{}: {error}", elf.display())),
        }
        linker.arg("--noinhibit-exec");
    }
    let output = linker
        .output()
        .map_err(|error| format!("mips64-elf-ld: {error}"))?;
    if output.status.success() && elf.is_file() {
        return Ok(());
    }
    if !quiet {
        eprint!("{}", String::from_utf8_lossy(&output.stderr));
    }
    let stage = if has_provisional_symbols {
        "wave measurement"
    } else {
        "trial placement"
    };
    Err(format!(
        "mips64-elf-ld did not produce an ELF during {stage}"
    ))
}

pub fn fix_headers(args: &[OsString], legacy: bool) -> Result<(), String> {
    if args.is_empty()
        || args
            .iter()
            .any(|arg| arg.as_encoded_bytes().starts_with(b"-"))
    {
        return Err("expected one or more ROM file paths".into());
    }
    let boot = read_limited(&boot_path()?, CODE_START - IPL3_START)?;
    if boot.len() != CODE_START - IPL3_START {
        return Err("boot.6102 must be exactly 4032 bytes".into());
    }
    let minimum = if legacy { CODE_START } else { CHECKSUM_END };
    for arg in args {
        let path = output::destination(Path::new(arg))?;
        let mut rom = read_limited(&path, MAX_SIZE)?;
        if rom.len() < minimum || !rom.starts_with(&[0x80, 0x37, 0x12, 0x40]) {
            return Err(format!(
                "{}: expected a big-endian N64 ROM of at least {minimum} bytes",
                path.display()
            ));
        }
        let ipl3 = &mut rom[IPL3_START..CODE_START];
        let replace_boot = ipl3 != boot;
        if replace_boot {
            if !legacy || !is_original_mild_boot(ipl3)? {
                // Do not replace the boot code or guess the checksum for a different boot image.
                return Err(format!(
                    "{}: ROM does not use the installed boot.6102",
                    path.display()
                ));
            }
            ipl3.copy_from_slice(&boot);
        }
        let pad = legacy && rom.len() < MAKEMASK_MIN_SIZE;
        if pad {
            rom.resize(MAKEMASK_MIN_SIZE, 0xff);
        }
        let checksum_changed = update_checksum(&mut rom);
        if replace_boot || pad || checksum_changed {
            let permissions = fs::metadata(&path)
                .map_err(|e| format!("{}: {e}", path.display()))?
                .permissions();
            let scratch = Scratch::create_in(path.parent().ok_or("ROM needs a parent directory")?)?;
            let staged = scratch.path().join("rom");
            write(&staged, &rom)?;
            fs::set_permissions(&staged, permissions)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            fs::rename(staged, &path).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    Ok(())
}

fn is_original_mild_boot(ipl3: &[u8]) -> Result<bool, String> {
    use std::io::Write;
    use std::process::Stdio;

    // All 4032 bytes from a stock MILD 1.01 ROM, before running MAKEMASK.
    const MILD_BOOT_SHA256: &str =
        "0527b1fe88c2328e96fe4403d954ffb0c167c1e3e95eb8a84b5edde77186b78b";
    let mut child = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| format!("could not run sha256sum: {error}"))?;
    let written = child.stdin.take().unwrap().write_all(ipl3);
    let output = child
        .wait_with_output()
        .map_err(|error| format!("sha256sum: {error}"))?;
    written.map_err(|error| format!("sha256sum: {error}"))?;
    if !output.status.success() {
        return Err(format!("sha256sum failed ({})", output.status));
    }
    let line = String::from_utf8_lossy(&output.stdout);
    Ok(line.split_whitespace().next() == Some(MILD_BOOT_SHA256))
}

fn assemble(source: &Path, object: &Path, contents: &str) -> Result<(), String> {
    write(source, contents.as_bytes())?;
    run(Command::new("mips64-elf-as")
        .args(["--fatal-warnings", "-EB", "-march=vr4300", "-mabi=32"])
        .arg("-o")
        .arg(object)
        .arg(source))
}

fn boot_path() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("N64ROM_IPL3") {
        return Ok(path.into());
    }
    let binary = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(binary.with_file_name("boot.6102"))
}

fn run(command: &mut Command) -> Result<(), String> {
    let program = command.get_program().to_string_lossy().into_owned();
    let status = command.status().map_err(|e| format!("{program}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} failed ({status})"))
    }
}

pub(crate) fn read_limited(path: &Path, max: usize) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(max as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() > max {
        return Err(format!("{} exceeds {max} bytes", path.display()));
    }
    Ok(bytes)
}

fn write(path: &Path, data: &[u8]) -> Result<(), String> {
    fs::write(path, data).map_err(|e| format!("{}: {e}", path.display()))
}

fn image(ipl3: &[u8], payload: &[u8], minimum: usize, entry: u32) -> Result<Vec<u8>, String> {
    if ipl3.len() != CODE_START - IPL3_START {
        return Err("boot.6102 must be exactly 4032 bytes".into());
    }
    if payload.is_empty() || payload.len() > MAX_SIZE - CODE_START || minimum > MAX_SIZE {
        return Err("invalid ROM payload or requested size".into());
    }

    let size = (CODE_START + payload.len())
        .max(minimum)
        .max(CHECKSUM_END)
        .next_multiple_of(4);
    let mut rom = vec![0; size];
    // The ROM header tells IPL3 where to load and start the linked startup code.
    rom[..16].copy_from_slice(&[
        0x80, 0x37, 0x12, 0x40, 0, 0, 0, 0x0f, 0, 0, 0, 0, 0, 0, 0x14, 0x4c,
    ]);
    rom[8..12].copy_from_slice(&entry.to_be_bytes());
    rom[IPL3_START..CODE_START].copy_from_slice(ipl3);
    let payload_end = CODE_START + payload.len();
    rom[CODE_START..payload_end].copy_from_slice(payload);
    // MILD fills the extra space requested by -s with 0xff. Do not change
    // the linker layout or padding added only to cover the checksum region.
    if minimum > payload_end {
        rom[payload_end..minimum].fill(0xff);
    }
    update_checksum(&mut rom);
    Ok(rom)
}

fn update_checksum(rom: &mut [u8]) -> bool {
    let (first, second) = checksum_6102(&rom[CODE_START..CHECKSUM_END]);
    let first = first.to_be_bytes();
    let second = second.to_be_bytes();
    let changed = rom[0x10..0x14] != first || rom[0x14..0x18] != second;
    rom[0x10..0x14].copy_from_slice(&first);
    rom[0x14..0x18].copy_from_slice(&second);
    changed
}

// The 6102 checksum covers the first 1 MiB after the boot data, including any padding.
// MAKEMASK 2.02 starts all six accumulators with the same 6102 seed.
// When the input word equals the mix accumulator, it uses the rotated word.
fn checksum_6102(payload: &[u8]) -> (u32, u32) {
    let seed = 0xf8ca_4ddc_u32;
    let (mut sum, mut carry, mut xor, mut rot, mut mix, mut total) =
        (seed, seed, seed, seed, seed, seed);
    for &chunk in payload.as_chunks::<4>().0 {
        let word = u32::from_be_bytes(chunk);
        let (next, overflow) = sum.overflowing_add(word);
        sum = next;
        carry = carry.wrapping_add(u32::from(overflow));
        xor ^= word;
        let rotated = word.rotate_left(word & 31);
        rot = rot.wrapping_add(rotated);
        mix ^= if mix >= word { rotated } else { sum ^ word };
        total = total.wrapping_add(word ^ rot);
    }
    (sum ^ carry ^ xor, rot ^ mix ^ total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_boot_and_payload_and_pads_to_requested_size() {
        let boot = [0x55; CODE_START - IPL3_START];
        let image = image(&boot, &[1, 2, 3, 4], 1_179_648, 0x801f_ffc0).unwrap();
        assert_eq!(image.len(), 1_179_648);
        assert_eq!(&image[8..12], &0x801f_ffc0_u32.to_be_bytes());
        assert_eq!(&image[IPL3_START..CODE_START], &boot);
        assert_eq!(&image[CODE_START..CODE_START + 4], &[1, 2, 3, 4]);
        assert!(image[CODE_START + 4..].iter().all(|&b| b == 0xff));
    }

    #[test]
    fn converts_mild_rom_sizes_to_bytes() {
        for (size, bytes) in [
            ("9", 1_179_648),
            ("16", 2_097_152),
            ("32", 4_194_304),
            ("512", 67_108_864),
        ] {
            let args = ["-s", size, "spec"].map(OsString::from);
            assert_eq!(
                parse_build_options(&args, true).unwrap().minimum_rom_bytes,
                bytes
            );
        }
        let args = ["-s", "513", "spec"].map(OsString::from);
        assert!(parse_build_options(&args, true).is_err());
    }

    #[test]
    fn legacy_build_accepts_attached_options_and_overlap_flags() {
        let args = ["-E", "-w", "-rgame.n64", "-egame.out", "-s9", "spec"].map(OsString::from);
        let options = parse_build_options(&args, true).unwrap();
        assert_eq!(options.rom_file.file_name().unwrap(), "game.n64");
        assert_eq!(options.elf_file.unwrap().file_name().unwrap(), "game.out");
        assert_eq!(options.minimum_rom_bytes, 1_179_648);
        assert!(matches!(options.overlap, elf::RamOverlap::Ignore));
    }

    #[test]
    fn rejects_disk_mode_instead_of_defining_a_macro() {
        let args = ["-DD64", "spec"].map(OsString::from);
        for legacy in [true, false] {
            let error = parse_build_options(&args, legacy).err().unwrap();
            assert_eq!(error, "64DD disk images are not supported (-DD64)");
        }
    }

    #[test]
    fn leaves_checksum_only_padding_zeroed() {
        let boot = [0; CODE_START - IPL3_START];
        let image = image(&boot, &[1, 2, 3, 4], 0, 0x8000_0400).unwrap();
        assert_eq!(image.len(), CHECKSUM_END);
        assert!(image[CODE_START + 4..].iter().all(|&b| b == 0));
    }

    #[test]
    fn checksum_of_zeroed_payload() {
        assert_eq!(
            checksum_6102(&vec![0; 0x100000]),
            (0xf8ca_4ddc, 0x303a_4ddc)
        );
    }

    #[test]
    fn checksum_uses_the_rotated_word_when_the_values_are_equal() {
        let mut payload = vec![0; CHECKSUM_END - CODE_START];
        // The first word equals the initial accumulator, exercising IPL3's equality branch.
        payload[..4].copy_from_slice(&0xf8ca_4ddc_u32.to_be_bytes());
        assert_eq!(checksum_6102(&payload), (0x095e_d665, 0xd4e4_0130));
    }

    #[test]
    fn repairing_header_updates_only_the_checksum_words() {
        let boot = [0x55; CODE_START - IPL3_START];
        let original = image(&boot, &[1, 2, 3, 4], 0, 0x8000_0400).unwrap();
        let mut damaged = original.clone();
        damaged[0x10..0x18].fill(0);
        assert!(update_checksum(&mut damaged));
        assert_eq!(damaged, original);
        assert!(!update_checksum(&mut damaged));
    }

    #[test]
    fn rejects_wrong_size_boot_data() {
        assert!(image(&[0; 16], &[1], 0, 0x8000_0400).is_err());
    }
}
