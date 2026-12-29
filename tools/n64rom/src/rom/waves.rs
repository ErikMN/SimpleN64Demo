// Links specs with more than one wave into one ROM and a separate ELF for each wave.
// Measures the segments first, then links again with their final ROM offsets so shared data is stored once.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{
    CODE_START, IPL3_START, LinkTools, LinkedWave, MAX_SIZE, boot_path, image, read_limited,
};
use crate::spec::linker::{BOOT_LOAD_SIZE, StartupPlacement, Wave, WaveRom};
use crate::{elf, output};

const ROM_SYMBOLS: [&str; 2] = ["RomStart", "RomEnd"];
const RAM_SYMBOLS: [&str; 9] = [
    "Start",
    "End",
    "TextStart",
    "TextEnd",
    "DataStart",
    "DataEnd",
    "BssStart",
    "BssEnd",
    "BssSize",
];

pub(super) fn build(
    tools: &LinkTools<'_>,
    waves: &[Wave<'_>],
    (rom_file, elf_file): (&Path, &Path),
    destinations: &[PathBuf],
    minimum_rom_bytes: usize,
    print_map: bool,
    overlap: &elf::RamOverlap,
) -> Result<(), String> {
    let segment_names = segment_names(waves);
    let boot_segment = waves[0].boot_segment_name();
    let (mut plan, startup_overlaps) =
        measure_rom_layout(tools, waves, &segment_names, boot_segment)?;
    let mut tools = *tools;
    if startup_overlaps && waves[0].has_startup_fallback() {
        // BOOT is shared. If one wave needs the fallback, every wave must use it.
        let candidate = LinkTools {
            startup: StartupPlacement::Default,
            quiet: true,
            ..tools
        };
        if let Ok((candidate_plan, false)) =
            measure_rom_layout(&candidate, waves, &segment_names, boot_segment)
            && waves.iter().all(|wave| {
                // A provisional ELF can survive a relocation that the final offsets cannot fit.
                link_resolved_wave(
                    &candidate,
                    wave,
                    &segment_names,
                    &candidate_plan,
                    false,
                    &elf::RamOverlap::Ignore,
                )
                .is_ok_and(|linked| !linked.startup_overlaps)
            })
        {
            tools.startup = candidate.startup;
            plan = candidate_plan;
        }
    }

    // The extracted payload starts after the header and boot code, at CODE_START.
    let startup_end = plan.rom_offsets[boot_segment] as usize - CODE_START;
    let mut payload = vec![0; plan.rom_end as usize - CODE_START];
    let mut startup_entry = None;
    let mut packed_segments = HashSet::new();
    let mut wave_elfs = Vec::new();
    // Link again using the real ROM offsets for every wave. Shared segments
    // must resolve to the same bytes, since only one copy will be on cartridge.
    for (wave, destination) in waves.iter().zip(destinations) {
        let linked = link_resolved_wave(&tools, wave, &segment_names, &plan, print_map, overlap)?;
        // Read the symbols and ROM bytes before linking the next wave.
        // Each link replaces the temporary demo.elf that nm and objcopy read.
        let symbols = read_linked_symbols(tools.directory)?;
        let wave_payload = tools.payload_from_last_link(linked.has_raw)?;
        let startup = wave_payload
            .get(..startup_end)
            .ok_or("linked wave has no startup bytes")?;
        let address = elf::entry_address(&linked.elf)?;
        if let Some(first) = startup_entry {
            if first != address || payload[..startup_end] != *startup {
                return Err(format!(
                    "wave {:?}: startup differs from the first wave",
                    wave.name
                ));
            }
        } else {
            startup_entry = Some(address);
            payload[..startup_end].copy_from_slice(startup);
        }
        for (name, _) in wave.segments() {
            let range = plan.checked_rom_range(wave.name, name, &symbols)?;
            if range.is_empty() {
                continue;
            }
            let start = range.start as usize - CODE_START;
            let end = range.end as usize - CODE_START;
            let segment_bytes = wave_payload.get(start..end).ok_or_else(|| {
                format!(
                    "wave {:?}: segment {name:?} is missing ROM bytes",
                    wave.name
                )
            })?;
            let rom_region = &mut payload[start..end];
            if packed_segments.insert(name) {
                rom_region.copy_from_slice(segment_bytes);
            } else if rom_region != segment_bytes {
                return Err(format!(
                    "wave {:?}: shared segment {name:?} has different ROM bytes",
                    wave.name
                ));
            }
        }
        wave_elfs.push((destination, linked.elf));
    }

    let ipl3 = read_limited(&boot_path()?, CODE_START - IPL3_START)?;
    let rom = image(
        &ipl3,
        &payload,
        minimum_rom_bytes,
        startup_entry.ok_or("no linked wave")?,
    )?;
    let mut outputs: Vec<_> = wave_elfs
        .iter()
        .map(|(path, elf)| (path.as_path(), elf.as_slice()))
        .collect();
    if wave_elfs[0].0.as_path() != elf_file {
        outputs.push((elf_file, &wave_elfs[0].1));
    }
    outputs.push((rom_file, &rom));
    output::publish(&outputs)
}

fn link_resolved_wave(
    tools: &LinkTools<'_>,
    wave: &Wave<'_>,
    segment_names: &[&str],
    plan: &RomLayoutPlan<'_>,
    print_map: bool,
    overlap: &elf::RamOverlap,
) -> Result<LinkedWave, String> {
    let other_symbols = other_wave_symbols(wave, segment_names, Some(&plan.symbols));
    tools.link(
        wave,
        Some(&WaveRom {
            rom_offsets: &plan.rom_offsets,
            rom_end: Some(plan.rom_end),
            other_wave_symbols: &other_symbols,
        }),
        print_map,
        overlap,
    )
}

fn measure_rom_layout<'a>(
    tools: &LinkTools<'_>,
    waves: &[Wave<'a>],
    segment_names: &[&str],
    boot_segment: &str,
) -> Result<(RomLayoutPlan<'a>, bool), String> {
    let mut plan = RomLayoutPlan::default();
    let mut startup_overlaps = false;

    // Link each wave once to measure its segments. References to other waves
    // use placeholder values here, so none of these bytes go into the ROM.
    for wave in waves {
        if wave.boot_segment_name() != boot_segment {
            return Err(format!(
                "wave {:?}: all waves must share the same BOOT segment",
                wave.name
            ));
        }
        let other_symbols = other_wave_symbols(wave, segment_names, None);
        let linked = tools.link(
            wave,
            Some(&WaveRom {
                rom_offsets: &HashMap::new(),
                rom_end: None,
                other_wave_symbols: &other_symbols,
            }),
            false,
            &elf::RamOverlap::Ignore,
        )?;
        startup_overlaps |= linked.startup_overlaps;
        let symbols = read_linked_symbols(tools.directory)?;
        // The measurement link can retain an ELF despite a failed assertion.
        // Never select a startup placement whose BOOT data cannot be loaded.
        let boot_range = rom_range(&symbols, boot_segment)?;
        if boot_range.is_empty() {
            return Err(format!(
                "wave {:?}: BOOT segment has no initialized ROM data",
                wave.name
            ));
        }
        if boot_range.end > CODE_START as u32 + BOOT_LOAD_SIZE {
            return Err(format!(
                "wave {:?}: BOOT data exceeds the initial 1 MiB ROM load",
                wave.name
            ));
        }
        plan.add_wave(wave, &symbols)?;
    }
    Ok((plan, startup_overlaps))
}

fn wave_filename(name: &str) -> Result<&Path, String> {
    let path = Path::new(name);
    if path.file_name() != Some(path.as_os_str()) {
        return Err(format!("wave {name:?}: use a filename, not a path"));
    }
    Ok(path)
}

pub(super) fn default_elf_destination(first_wave: &str) -> Result<PathBuf, String> {
    wave_filename(first_wave)?;
    // MILD appends the suffix even when the wave name already has an extension.
    let path = output::destination(Path::new(&format!("{first_wave}.out")))?;
    check_wave_output(&path)?;
    Ok(path)
}

pub(super) fn elf_destinations(
    waves: &[Wave<'_>],
    elf: &Path,
    rom: &Path,
) -> Result<Vec<PathBuf>, String> {
    let parent = elf.parent().ok_or("ELF output needs a parent directory")?;
    waves
        .iter()
        .enumerate()
        .map(|(index, wave)| {
            let name = wave_filename(wave.name)?;
            let path = output::destination(&parent.join(name))?;
            if path == rom || index != 0 && path == elf {
                return Err(format!(
                    "wave {:?}: ELF filename conflicts with another output",
                    wave.name
                ));
            }
            check_wave_output(&path)?;
            Ok(path)
        })
        .collect()
}

fn check_wave_output(path: &Path) -> Result<(), String> {
    let mut existing = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    // These filenames come from the spec, not from -e. Don't replace a source
    // file or a relocatable input object that happens to have the same name.
    let mut header = [0; 20];
    if existing.read_exact(&mut header).is_ok()
        && header.starts_with(b"\x7fELF\x01\x02\x01")
        && header[16..20] == [0, 2, 0, 8]
    {
        return Ok(());
    }
    Err(format!(
        "{}: wave output would replace a file that is not a linked MIPS ELF",
        path.display()
    ))
}

fn segment_names<'a>(waves: &[Wave<'a>]) -> Vec<&'a str> {
    let mut seen = HashSet::new();
    waves
        .iter()
        .flat_map(Wave::segments)
        .map(|(name, _)| name)
        .filter(|&name| seen.insert(name))
        .collect()
}

fn other_wave_symbols(
    wave: &Wave<'_>,
    segment_names: &[&str],
    resolved: Option<&Symbols>,
) -> Vec<(String, u32)> {
    let local: HashSet<_> = wave.segments().map(|(name, _)| name).collect();
    let mut external = Vec::new();
    for &name in segment_names {
        if local.contains(name) {
            continue;
        }
        for suffix in ROM_SYMBOLS.into_iter().chain(RAM_SYMBOLS) {
            let symbol = segment_symbol(name, suffix);
            let value = match resolved {
                // In the final link, only supply symbols the owning wave actually defined.
                Some(values) => {
                    let Some(&value) = values.get(&symbol) else {
                        continue;
                    };
                    value
                }
                None => 0, // Placeholder for the measurement link.
            };
            external.push((symbol, value));
        }
    }
    external
}

type Symbols = HashMap<String, u32>;

fn segment_symbol(name: &str, suffix: &str) -> String {
    format!("_{name}Segment{suffix}")
}

fn read_linked_symbols(directory: &Path) -> Result<Symbols, String> {
    let output = Command::new("mips64-elf-nm")
        .args(["--defined-only", "-P"])
        .arg(directory.join("demo.elf"))
        .output()
        .map_err(|error| format!("mips64-elf-nm: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "mips64-elf-nm: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let name = fields.next()?;
            fields.next()?;
            // GNU nm sign-extends 32-bit MIPS addresses when built on a 64-bit host.
            let value = u64::from_str_radix(fields.next()?, 16).ok()? as u32;
            Some((name.into(), value))
        })
        .collect())
}

fn rom_range(symbols: &Symbols, name: &str) -> Result<Range<u32>, String> {
    let value = |suffix| {
        symbols
            .get(&segment_symbol(name, suffix))
            .copied()
            .ok_or_else(|| format!("segment {name:?}: missing {suffix} in linked ELF"))
    };
    let (start, end) = (value("RomStart")?, value("RomEnd")?);
    if start < CODE_START as u32 || end < start || end > MAX_SIZE as u32 {
        return Err(format!(
            "segment {name:?}: invalid ROM range {start:#x}..{end:#x}"
        ));
    }
    Ok(start..end)
}

#[derive(Default)]
struct RomLayoutPlan<'a> {
    rom_offsets: HashMap<&'a str, u32>,
    symbols: Symbols,
    next_rom_offset: u32,
    rom_end: u32,
}

impl<'a> RomLayoutPlan<'a> {
    fn add_wave(&mut self, wave: &Wave<'a>, measured: &Symbols) -> Result<(), String> {
        for (name, align) in wave.segments() {
            let range = rom_range(measured, name)?;
            if let Some(&offset) = self.rom_offsets.get(name) {
                self.check_layout(wave.name, name, measured, range.end - range.start, offset)?;
                continue;
            }

            // Preserve the gap from startup to BOOT. After that, append each
            // segment at its first appearance and reuse that offset in later waves.
            let offset = if self.rom_offsets.is_empty() {
                range.start
            } else {
                self.next_rom_offset
                    .checked_next_multiple_of(align)
                    .ok_or("ROM offset overflow")?
            };
            let end = offset
                .checked_add(range.end - range.start)
                .filter(|&end| end <= MAX_SIZE as u32)
                .ok_or_else(|| {
                    format!("segment {name:?}: combined ROM exceeds {MAX_SIZE} bytes")
                })?;
            self.rom_offsets.insert(name, offset);
            self.symbols
                .insert(segment_symbol(name, "RomStart"), offset);
            self.symbols.insert(segment_symbol(name, "RomEnd"), end);
            // Empty segments can affect where the next segment starts,
            // but they do not add bytes to the packed ROM.
            self.next_rom_offset = end;
            if !range.is_empty() {
                self.rom_end = end;
            }
            for suffix in RAM_SYMBOLS {
                let key = segment_symbol(name, suffix);
                if let Some(&value) = measured.get(&key) {
                    self.symbols.insert(key, value);
                }
            }
        }
        Ok(())
    }

    fn checked_rom_range(
        &self,
        wave: &str,
        name: &str,
        measured: &Symbols,
    ) -> Result<Range<u32>, String> {
        let range = rom_range(measured, name)?;
        if range.start != self.rom_offsets[name] {
            return Err(format!(
                "wave {wave:?}: segment {name:?} changed ROM offset after linking"
            ));
        }
        self.check_layout(wave, name, measured, range.end - range.start, range.start)?;
        Ok(range)
    }

    fn check_layout(
        &self,
        wave: &str,
        name: &str,
        measured: &Symbols,
        size: u32,
        start: u32,
    ) -> Result<(), String> {
        let expected_end = self.symbols[&segment_symbol(name, "RomEnd")];
        if expected_end - start != size
            || RAM_SYMBOLS.iter().any(|suffix| {
                let key = segment_symbol(name, suffix);
                measured.get(&key) != self.symbols.get(&key)
            })
        {
            return Err(format!(
                "wave {wave:?}: segment {name:?} changed size or RAM layout between links"
            ));
        }
        Ok(())
    }
}
