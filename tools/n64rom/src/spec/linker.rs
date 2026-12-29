// Turns a wave's placement rules into a GNU ld script.
// Assigns RAM addresses and ROM offsets and emits the assembly used to include raw asset files.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use super::{Block, Keyword, Kind, Placement, Spec, number};
use crate::elf::{MAX_RDRAM, OutputSection, rdram_range};

const STARTUP_ADDRESS: u32 = 0x8000_0400;
pub(crate) const BOOT_LOAD_SIZE: u32 = 1024 * 1024;
// Leave room below BOOT for the 64-byte startup and the SDK's boot parameters and NMI buffer.
const MIN_BOOT_OFFSET: u32 = 0x400;
const STARTUP_SPACE: u32 = 64;
const ROM_START: usize = crate::rom::CODE_START;
const INITIALIZED_SECTIONS: [&str; 4] = [".text", ".data", ".rodata", ".sdata"];

pub fn emit(spec: &Spec<'_>, root: Option<&str>) -> Result<Layout, String> {
    const RAW_OBJECT: &str = "raw.o";
    let layout = emit_with_startup(spec, root, "startup.o", RAW_OBJECT)?;
    if !layout.raw_assembly.is_empty() {
        // The standalone commands share an output name. Unlike build, they do not have a
        // private scratch directory to keep the generated object separate from spec inputs.
        let generated = resolved_path(RAW_OBJECT);
        for block in single_wave(spec)?.segments {
            for include in &block.includes {
                let input = object_path(include.name, root)?;
                if resolved_path(&input) == generated {
                    return Err(block.error_at(
                        include.location,
                        format_args!(
                            "input {input:?} conflicts with generated RAW object {RAW_OBJECT}"
                        ),
                    ));
                }
            }
        }
    }
    Ok(layout)
}

fn resolved_path(path: &str) -> PathBuf {
    let path = Path::new(path);
    if let Ok(existing) = path.canonicalize() {
        return existing;
    }
    // A generated object need not exist yet. Resolve its parent when possible.
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    if let Some((parent, name)) = absolute.parent().zip(absolute.file_name())
        && let Ok(parent) = parent.canonicalize()
    {
        return parent.join(name);
    }
    absolute
}

pub struct Layout {
    pub script: String,
    pub raw_assembly: String,
    pub sections: Vec<OutputSection>,
}

pub struct Wave<'a> {
    pub name: &'a str,
    spec: &'a Spec<'a>,
    segments: Vec<&'a Block<'a>>,
}

fn layout_alignment(block: &Block<'_>) -> u32 {
    // Keep the normal 16-byte alignment when a spec requests only 4 or 8 bytes.
    block.segment.align.unwrap_or(16).max(16)
}

impl<'a> Wave<'a> {
    pub fn boot_segment_name(&self) -> &'a str {
        // Wave construction validates that BOOT exists and puts it first.
        self.segments[0].name.unwrap()
    }

    pub fn has_startup_fallback(&self) -> bool {
        let Some(Placement::Address(address)) = self.segments[0].segment.placement else {
            return false;
        };
        // At the default address there must still be room to reach fixed BOOT.
        let window = MIN_BOOT_OFFSET + STARTUP_SPACE + 1..MIN_BOOT_OFFSET + BOOT_LOAD_SIZE;
        rdram_range(address, 1).is_some_and(|range| window.contains(&range.start))
    }

    pub fn segments(&self) -> impl Iterator<Item = (&'a str, u32)> + '_ {
        self.segments
            .iter()
            .map(|block| (block.name.unwrap(), layout_alignment(block)))
    }

    pub fn input_paths(&self, root: Option<&str>) -> impl Iterator<Item = Result<String, String>> {
        self.segments.iter().flat_map(move |block| {
            block.includes.iter().map(move |include| {
                object_path(include.name, root)
                    .map_err(|error| block.error_at(include.location, error))
            })
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StartupPlacement {
    Compact,
    Default,
}

pub struct WaveRom<'a> {
    pub rom_offsets: &'a HashMap<&'a str, u32>,
    pub rom_end: Option<u32>,
    pub other_wave_symbols: &'a [(String, u32)],
}

impl<'a> WaveRom<'a> {
    pub fn provisional_symbols(&self) -> Option<&'a [(String, u32)]> {
        (self.rom_end.is_none() && !self.other_wave_symbols.is_empty())
            .then_some(self.other_wave_symbols)
    }
}

pub fn emit_with_startup(
    spec: &Spec<'_>,
    root: Option<&str>,
    startup: &str,
    raw_object: &str,
) -> Result<Layout, String> {
    emit_wave(
        &single_wave(spec)?,
        root,
        startup,
        raw_object,
        None,
        StartupPlacement::Compact,
        false,
    )
}

pub fn emit_wave(
    wave: &Wave<'_>,
    root: Option<&str>,
    startup: &str,
    raw_object: &str,
    rom: Option<&WaveRom<'_>>,
    placement: StartupPlacement,
    inspect_inputs: bool,
) -> Result<Layout, String> {
    if let Some(block) = wave
        .spec
        .blocks
        .iter()
        .find(|block| block.segment.lba.is_some())
    {
        return Err(block.directive_error(
            Keyword::Lba,
            "64DD disk images are not supported (lba directive)",
        ));
    }
    let startup = object_path(startup, None)?;
    let segments = &wave.segments;
    let (boot, rest) = segments.split_first().ok_or("wave has no segments")?;
    let boot_name =
        symbol(boot.name.ok_or("BOOT segment has no name")?).map_err(|error| boot.error(error))?;
    let entry = boot
        .segment
        .entry
        .ok_or_else(|| boot.error("BOOT segment needs an entry directive"))?;
    let entry = symbol(entry)
        .map_err(|error| boot.directive_error(Keyword::Entry, format_args!("entry: {error}")))?;
    let stack = boot
        .segment
        .stack
        .ok_or_else(|| boot.error("BOOT segment needs a stack directive"))?;
    let (stack, stack_symbol) = stack_expression(stack)
        .map_err(|error| boot.directive_error(Keyword::Stack, format_args!("stack: {error}")))?;
    // IPL3 starts loading at the startup address written into the ROM header.
    let startup_address = match boot.segment.placement {
        Some(Placement::Address(address)) => {
            let boot_range = rdram_range(address, 1).ok_or_else(|| {
                boot.placement_error(format_args!(
                    "BOOT address {address:#010x} is outside RDRAM"
                ))
            })?;
            if boot_range.start < MIN_BOOT_OFFSET {
                return Err(boot.placement_error(format_args!(
                    "BOOT address {address:#010x} must be at physical offset {MIN_BOOT_OFFSET:#x} or later to protect the boot parameters and NMI buffer"
                )));
            }
            match placement {
                StartupPlacement::Compact => address - STARTUP_SPACE,
                StartupPlacement::Default => address - boot_range.start + MIN_BOOT_OFFSET,
            }
        }
        _ => STARTUP_ADDRESS,
    };
    rdram_range(startup_address, BOOT_LOAD_SIZE).ok_or_else(|| {
        boot.placement_error(format_args!(
            "initial 1 MiB ROM load at {startup_address:#010x} does not fit in RDRAM"
        ))
    })?;

    let mut script = format!(
        "ENTRY(_start)\n\nSECTIONS\n{{\n\
         {i}_BootEntry = {entry};\n{i}_BootStack = {stack};\n\
         {i}_BootBssStart = _{boot_name}SegmentBssStart;\n\
         {i}_BootBssEnd = _{boot_name}SegmentBssEnd;\n\n\
         {i}.startup 0x{startup_address:08x} : AT(0x{ROM_START:x})\n\
         {i}{{\n{i}{i}\"{startup}\"(.text .text.*)\n{i}}}\n\
         {i}ASSERT(_start == ADDR(.startup), \"_start must begin startup.o's text\")\n\
         {i}_rom = ALIGN(LOADADDR(.startup) + SIZEOF(.startup), 16);\n",
        i = "  ",
    );

    if let Some(rom) = rom {
        for (name, value) in rom.other_wave_symbols {
            writeln!(script, "  PROVIDE({name} = 0x{value:08x});").unwrap();
        }
    }

    let mut sections = vec![OutputSection {
        name: ".startup".into(),
        bss: false,
        slot: None,
    }];
    let mut used_inputs = HashSet::from([startup]);
    let mut placed_object_slots = HashMap::new();
    let mut raw_assembly = String::new();
    let raw_object = object_path(raw_object, None)?;
    for (index, block) in segments.iter().enumerate() {
        let name =
            symbol(block.name.ok_or("segment has no name")?).map_err(|error| block.error(error))?;
        let flags = block.segment.flags.unwrap_or_default();
        let is_boot = index == 0;
        if let Some(align) = block.segment.align
            && (align < 4 || !align.is_power_of_two())
        {
            return Err(block.directive_error(
                Keyword::Align,
                format_args!("align must be a power of two of at least 4 bytes, got {align}"),
            ));
        }
        let align = layout_alignment(block);
        let global_offset = rom.and_then(|rom| rom.rom_offsets.get(name));
        if let Some(offset) = global_offset {
            writeln!(script, "  _rom = 0x{offset:08x};").unwrap();
        }
        let raw = flags.is_empty() || flags == "RAW";
        if raw && !is_boot {
            if block.segment.placement.is_some() {
                return Err(block.placement_error(
                    "RAW segments have no RAM address; remove address, number or after",
                ));
            }
            if block.includes.is_empty() {
                return Err(block.error("no RAW files; add at least one include directive"));
            }
            let paths = block
                .includes
                .iter()
                .map(|include| {
                    object_path(include.name, root)
                        .map_err(|error| block.error_at(include.location, error))
                })
                .collect::<Result<Vec<_>, _>>()?;
            write_raw(
                &mut script,
                &mut raw_assembly,
                &raw_object,
                name,
                align,
                &paths,
            );
            write_size_limit(&mut script, name, "Rom", block.segment.maxsize);
            continue;
        }
        // BOOT implies OBJECT in MILD specs.
        if flags
            .split_whitespace()
            .any(|flag| flag != "OBJECT" && !(is_boot && flag == "BOOT"))
        {
            return Err(block.directive_error(
                Keyword::Flags,
                format_args!("unsupported flags {flags:?}; use OBJECT, RAW, BOOT or BOOT OBJECT"),
            ));
        }

        let (address_expression, rsp_slot) =
            resolve_object_placement(wave.spec, block, align, is_boot, &placed_object_slots)?;
        if block.includes.is_empty() {
            return Err(block.error("no object files; add at least one include directive"));
        }
        let mut inputs = Vec::new();
        for include in &block.includes {
            let path = object_path(include.name, root)
                .map_err(|error| block.error_at(include.location, error))?;
            if !used_inputs.insert(path.clone()) {
                return Err(block.error_at(
                    include.location,
                    format_args!("object file appears more than once: {path:?}"),
                ));
            }
            inputs.push(path);
        }
        // IMPORTANT: IPL3 copies startup and the initialized BOOT data into RAM together.
        // The distance from the start of .startup to BOOT must be the same in ROM and RAM.
        if global_offset.is_none() {
            if is_boot
                && (align != 16 || matches!(block.segment.placement, Some(Placement::Address(_))))
            {
                writeln!(
                    script,
                    "  _rom = LOADADDR(.startup) + ({address_expression} - ADDR(.startup));"
                )
                .unwrap();
            } else if !is_boot && align != 16 {
                writeln!(script, "  _rom = ALIGN(_rom, {align});").unwrap();
            }
        }
        let ram_only = !is_boot && inspect_inputs && inputs_are_ram_only(&inputs);
        write_segment(&mut script, name, &address_expression, &inputs, ram_only);
        write_size_limit(&mut script, name, "", block.segment.maxsize);
        placed_object_slots.insert(name, rsp_slot);
        sections.push(OutputSection {
            name: format!(".n64.{name}"),
            bss: false,
            slot: rsp_slot,
        });
        sections.push(OutputSection {
            name: format!(".n64.{name}.bss"),
            bss: true,
            slot: rsp_slot,
        });
    }

    write_boot_assertions(&mut script, boot_name, stack_symbol, rom);
    for block in rest {
        if block.segment.entry.is_some() {
            return Err(block.directive_error(
                Keyword::Entry,
                "entry is only supported on the BOOT segment",
            ));
        }
        if block.segment.stack.is_some() {
            return Err(block.directive_error(
                Keyword::Stack,
                "stack is only supported on the BOOT segment",
            ));
        }
    }
    check_rom_sections(&mut script, segments, rom);
    // MILD exposes the start of BOOT to the program. The initial copy begins earlier, at startup.
    writeln!(script, "  _RomStart = _{boot_name}SegmentRomStart;").unwrap();
    // A final multi-wave link must see the end of the whole ROM, not just this wave.
    if let Some(end) = rom.and_then(|rom| rom.rom_end) {
        writeln!(script, "  _RomEnd = 0x{end:08x};").unwrap();
    } else {
        // _rom may already be aligned for another segment. Only stored bytes count.
        writeln!(script, "  _RomEnd = _n64romUsedEnd{};", segments.len()).unwrap();
    }
    script.push_str("  _RomSize = _RomEnd;\n");
    // Old SDK objects can cause modern GDB to crash on the merged ECOFF table.
    // The mixed address-range index is invalid too. Keep DWARF source data and symbols.
    script.push_str("  /DISCARD/ : { *(.eh_frame .MIPS.abiflags .mdebug .debug_aranges) }\n}\n");
    Ok(Layout {
        script,
        raw_assembly,
        sections,
    })
}

fn write_boot_assertions(
    script: &mut String,
    boot_name: &str,
    stack_symbol: Option<&str>,
    rom: Option<&WaveRom<'_>>,
) {
    writeln!(
        script,
        "\n  ASSERT(_{boot_name}SegmentStart >= ADDR(.startup) + SIZEOF(.startup), \"BOOT overlaps startup\")"
    ).unwrap();
    // IPL3 copies the first MiB. BSS is not stored in that copy because startup clears it.
    writeln!(
        script,
        "  ASSERT(_{boot_name}SegmentRomEnd <= LOADADDR(.startup) + {BOOT_LOAD_SIZE},\n    \"BOOT data exceeds the initial 1 MiB ROM load\")"
    )
    .unwrap();
    let text_start = format!("_{boot_name}SegmentTextStart");
    let text_end = format!("_{boot_name}SegmentTextEnd");
    writeln!(
        script,
        "  ASSERT(_BootEntry >= {text_start} && _BootEntry < {text_end},\n    \"BOOT entry must point into BOOT text\")"
    )
    .unwrap();
    script.push_str(concat!(
        "  ASSERT((_BootEntry & 3) == 0, \"BOOT entry must be word-aligned\")\n",
        "  ASSERT((_BootBssStart & 3) == 0 && (_BootBssEnd & 3) == 0, \"BOOT BSS must be word-aligned\")\n",
    ));
    // A cross-wave stack symbol has only a placeholder value during measurement.
    let stack_is_provisional = stack_symbol.is_some_and(|stack| {
        rom.and_then(WaveRom::provisional_symbols)
            .is_some_and(|symbols| symbols.iter().any(|(name, _)| name == stack))
    });
    if !stack_is_provisional {
        script.push_str("  ASSERT((_BootStack & 7) == 0, \"BOOT stack must be 8-byte aligned\")\n");
        // GNU ld can sign-extend MIPS symbols, but startup only uses the low 32 bits.
        let stack_address = "(_BootStack & 0xffffffff)";
        // The stack grows downward, so a pointer exactly at the end of RAM is valid.
        let cached_end = 0x8000_0000 + MAX_RDRAM;
        let uncached_end = 0xa000_0000 + MAX_RDRAM;
        writeln!(
            script,
            "  ASSERT(({stack_address} > 0x80000000 && {stack_address} <= 0x{cached_end:08x}) || \
             ({stack_address} > 0xa0000000 && {stack_address} <= 0x{uncached_end:08x}), \
             \"BOOT stack must point into cached or uncached RDRAM\")"
        )
        .unwrap();
    }
}

fn inputs_are_ram_only(inputs: &[String]) -> bool {
    for input in inputs {
        let sections_are_empty =
            crate::rom::read_limited(Path::new(input), 2 * crate::rom::MAX_SIZE).and_then(
                |object| crate::elf::initialized_sections_are_empty(&object, &INITIALIZED_SECTIONS),
            );
        if !matches!(sections_are_empty, Ok(true)) {
            return false;
        }
    }
    true
}

fn resolve_object_placement(
    spec: &Spec<'_>,
    block: &Block<'_>,
    align: u32,
    is_boot: bool,
    placed_object_slots: &HashMap<&str, Option<u32>>,
) -> Result<(String, Option<u32>), String> {
    // The address may be a linker expression. An "after" segment inherits
    // the target's RSP slot, so it isn't mistaken for a CPU RAM address.
    Ok(match block.segment.placement {
        Some(Placement::Address(address)) if address % align == 0 => {
            (format!("0x{address:08x}"), None)
        }
        Some(Placement::Address(address)) => {
            return Err(block.placement_error(format_args!(
                "address {address:#010x} must be {align}-byte aligned"
            )));
        }
        Some(Placement::Number(number)) if !is_boot && (0..=15).contains(&number) => {
            let address = number << 24;
            if address % align != 0 {
                return Err(block.placement_error(format_args!(
                    "segment {number} starts at {address:#010x}, which is not {align}-byte aligned"
                )));
            }
            (format!("0x{address:08x}"), Some(number))
        }
        Some(Placement::Number(_)) if is_boot => {
            return Err(block.placement_error("BOOT needs a RAM address, not a segment number"));
        }
        Some(Placement::Number(number)) => {
            return Err(
                block.placement_error(format_args!("segment number must be 0 to 15, got {number}"))
            );
        }
        Some(Placement::After(target)) if !is_boot => {
            let target = symbol(target)
                .map_err(|error| block.placement_error(format_args!("after: {error}")))?;
            let slot = placed_object_slots.get(target).copied().ok_or_else(|| {
                let defined = spec.blocks.iter().any(|candidate| {
                    candidate.kind == Kind::Segment && candidate.name == Some(target)
                });
                if defined {
                    block.placement_error(format_args!(
                        "after {target:?} requires that OBJECT segment earlier in the wave"
                    ))
                } else {
                    block
                        .placement_error(format_args!("after refers to unknown segment {target:?}"))
                }
            })?;
            (format!("ALIGN(_{target}SegmentEnd, {align})"), slot)
        }
        Some(Placement::After(_)) => {
            return Err(block.placement_error("BOOT cannot be placed after another segment"));
        }
        None if is_boot => (
            format!("ALIGN(ADDR(.startup) + SIZEOF(.startup), {align})"),
            None,
        ),
        None => {
            return Err(block.error("missing placement; add an address, number or after directive"));
        }
    })
}

pub fn waves<'a>(spec: &'a Spec<'a>) -> impl Iterator<Item = Result<Wave<'a>, String>> {
    spec.blocks
        .iter()
        .filter(|block| block.kind == Kind::Wave)
        .map(|block| wave(spec, block))
}

fn single_wave<'a>(spec: &'a Spec<'a>) -> Result<Wave<'a>, String> {
    let mut waves = spec.blocks.iter().filter(|block| block.kind == Kind::Wave);
    let wave_block = waves
        .next()
        .ok_or_else(|| format!("{}: linker script needs one wave", spec.file))?;
    if let Some(extra) = waves.next() {
        return Err(extra.error("this command needs one wave; use build for a multi-wave spec"));
    }
    wave(spec, wave_block)
}

fn wave<'a>(spec: &'a Spec<'a>, wave: &'a Block<'a>) -> Result<Wave<'a>, String> {
    let mut names = HashSet::new();
    let mut segments = Vec::new();
    for include in &wave.includes {
        if !names.insert(include.name) {
            return Err(wave.error_at(
                include.location,
                format_args!("segment {:?} is included twice", include.name),
            ));
        }
        let segment = spec
            .blocks
            .iter()
            .find(|block| block.kind == Kind::Segment && block.name == Some(include.name))
            .ok_or_else(|| {
                wave.error_at(
                    include.location,
                    format_args!("include refers to unknown segment {:?}", include.name),
                )
            })?;
        symbol(include.name).map_err(|error| segment.directive_error(Keyword::Name, error))?;
        segments.push(segment);
    }
    let mut boots = segments.iter().enumerate().filter(|(_, block)| {
        block
            .segment
            .flags
            .unwrap_or_default()
            .split_whitespace()
            .any(|flag| flag == "BOOT")
    });
    let (boot_index, _) = boots
        .next()
        .ok_or_else(|| wave.error("wave needs a BOOT segment"))?;
    if boots.next().is_some() {
        return Err(wave.error("wave has more than one BOOT segment"));
    }
    // IPL3 loads BOOT first even if the wave lists assets before it.
    // Preserve the relative order of every other segment.
    segments[..=boot_index].rotate_right(1);
    Ok(Wave {
        name: wave.name.unwrap(),
        spec,
        segments,
    })
}

fn symbol(name: &str) -> Result<&str, String> {
    let mut bytes = name.bytes();
    if bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        Ok(name)
    } else {
        Err(format!("unsupported linker identifier: {name:?}"))
    }
}

fn stack_expression(value: &str) -> Result<(String, Option<&str>), String> {
    if let Ok(address) = number(value) {
        return Ok((format!("0x{address:x}"), None));
    }
    if let Some((base, offset)) = value.split_once('+') {
        let base = symbol(base.trim())?;
        let offset = number(offset.trim())?;
        return Ok((format!("{base} + 0x{offset:x}"), Some(base)));
    }
    let base = symbol(value)?;
    Ok((base.to_owned(), Some(base)))
}

fn object_path(path: &str, root: Option<&str>) -> Result<String, String> {
    let path = if path.contains("$(ROOT)") {
        let root = root
            .filter(|root| !root.is_empty())
            .ok_or("ROOT is not set; source tools/init_n64_env.sh first")?;
        path.replace("$(ROOT)", root)
    } else {
        path.to_owned()
    };
    if path
        .chars()
        .any(|c| c.is_control() || matches!(c, '"' | '\\' | '*' | '?' | '[' | ']' | '$'))
    {
        return Err(format!("unsupported character in object path: {path:?}"));
    }
    Ok(path)
}

fn write_segment(
    script: &mut String,
    name: &str,
    address: &str,
    inputs: &[String],
    ram_only: bool,
) {
    let sym = format!("_{name}Segment");
    let section = format!(".n64.{name}");
    // An empty input can still make ld insert alignment bytes. Override alignment
    // only when there are no initialized bytes, and never override BSS alignment.
    let subalign = if ram_only { " SUBALIGN(1)" } else { "" };
    writeln!(
        script,
        "\n  {sym}RomStart = _rom;\n  {section} {address} : AT(_rom){subalign}\n  {{"
    )
    .unwrap();
    writeln!(script, "    {sym}Start = .;\n    {sym}TextStart = .;").unwrap();
    // Use the same section prefixes as input inspection, with text first so
    // the entry check can distinguish instructions from initialized data.
    let [text, data @ ..] = INITIALIZED_SECTIONS;
    write_inputs(script, inputs, &format!("{text} {text}.*"));
    writeln!(script, "    {sym}TextEnd = .;\n    {sym}DataStart = .;").unwrap();
    for prefix in data {
        write_inputs(script, inputs, &format!("{prefix} {prefix}.*"));
    }
    writeln!(script, "    . = ALIGN(16);\n    {sym}DataEnd = .;\n  }}").unwrap();

    // NOTE: Only initialized bytes advance the ROM offset. Include BSS when checking RAM overlap.
    writeln!(
        script,
        "  _rom += SIZEOF({section});\n  {sym}RomEnd = _rom;"
    )
    .unwrap();
    writeln!(
        script,
        "  {section}.bss ADDR({section}) + SIZEOF({section}) (NOLOAD) : AT(ADDR({section}.bss))\n  {{\n    {sym}BssStart = .;"
    ).unwrap();
    for pattern in [".sbss .sbss.*", ".scommon", ".bss .bss.*", "COMMON"] {
        write_inputs(script, inputs, pattern);
    }
    writeln!(
        script,
        "    . = ALIGN(16);\n    {sym}BssEnd = .;\n    {sym}End = .;\n  }}\n  {sym}BssSize = {sym}BssEnd - {sym}BssStart;"
    ).unwrap();
}

fn check_rom_sections(script: &mut String, segments: &[&Block<'_>], rom: Option<&WaveRom<'_>>) {
    let mut names: Vec<_> = segments.iter().map(|block| block.name.unwrap()).collect();
    if let Some(rom) = rom {
        // A shared segment can appear out of ROM order in a wave's final link.
        names.sort_by_key(|name| rom.rom_offsets.get(name).copied());
    }
    script.push_str("  _n64romUsedEnd0 = LOADADDR(.startup) + SIZEOF(.startup);\n");
    for (index, name) in names.into_iter().enumerate() {
        let start = format!("_{name}SegmentRomStart");
        let end = format!("_{name}SegmentRomEnd");
        let previous = format!("_n64romUsedEnd{index}");
        let used_end = format!("_n64romUsedEnd{}", index + 1);
        writeln!(
            script,
            "  ASSERT({start} >= LOADADDR(.startup) && {end} >= {start} && {end} <= 0x{:x}, \"{name} has an invalid ROM range\")\n\
             \x20 ASSERT({start} == {end} || {start} >= {previous}, \"{name} overlaps earlier ROM data\")\n\
             \x20 {used_end} = {start} == {end} ? {previous} : {end};",
            crate::rom::MAX_SIZE,
        )
        .unwrap();
    }
}

fn write_raw(
    script: &mut String,
    assembly: &mut String,
    object: &str,
    name: &str,
    align: u32,
    paths: &[String],
) {
    // INFO sections use ROM offsets without reserving any RAM in the debugger ELF.
    writeln!(
        script,
        "\n{i}_rom = ALIGN(_rom, {align});\n\
         {i}_{name}SegmentRomStart = _rom;\n\
         {i}.n64raw.{name} _rom (INFO) : {{ \"{object}\"(.n64raw.{name}) }}\n\
         {i}ASSERT(SIZEOF(.n64raw.{name}) > 0, \"{name} has no RAW data\")\n\
         {i}_rom += SIZEOF(.n64raw.{name});\n\
         {i}_{name}SegmentRomEnd = _rom;\n\
         {i}_rom = ALIGN(_rom, 16);",
        i = "  ",
    )
    .unwrap();
    writeln!(assembly, ".section .n64raw.{name},\"\",@progbits").unwrap();
    for path in paths {
        writeln!(assembly, ".incbin \"{path}\"").unwrap();
    }
}

fn write_size_limit(script: &mut String, name: &str, domain: &str, limit: Option<u32>) {
    if let Some(limit) = limit {
        writeln!(
            script,
            "  ASSERT(_{name}Segment{domain}End - _{name}Segment{domain}Start <= {limit}, \"{name} exceeds maxsize\")"
        )
        .unwrap();
    }
}

fn write_inputs(script: &mut String, inputs: &[String], pattern: &str) {
    for input in inputs {
        writeln!(script, "    \"{input}\"({pattern})").unwrap();
    }
}
