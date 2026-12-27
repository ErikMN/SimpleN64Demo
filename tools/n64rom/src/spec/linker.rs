use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use super::{Block, Kind, Placement, Spec, number};
use crate::elf::OutputSection;

const STARTUP_ADDRESS: u32 = 0x8000_0400;
const BOOT_LOAD_SIZE: u32 = 1024 * 1024;
const STARTUP_SPACE: u32 = 64;
const ROM_START: usize = crate::rom::CODE_START;

pub fn emit(spec: &Spec<'_>, root: Option<&str>) -> Result<Layout, String> {
    const RAW_OBJECT: &str = "raw.o";
    let layout = emit_with_startup(spec, root, "startup.o", RAW_OBJECT)?;
    if !layout.raw_assembly.is_empty() {
        // The standalone commands share an output name. Unlike build, they do not have a
        // private scratch directory to keep the generated object separate from spec inputs.
        let generated = resolved_path(RAW_OBJECT);
        for block in ordered_segments(spec)? {
            for include in &block.includes {
                let input = object_path(include.name, root)?;
                if resolved_path(&input) == generated {
                    return Err(format!(
                        "input {input:?} conflicts with generated RAW object {RAW_OBJECT}"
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

pub fn emit_with_startup(
    spec: &Spec<'_>,
    root: Option<&str>,
    startup: &str,
    raw_object: &str,
) -> Result<Layout, String> {
    if spec.blocks.iter().any(|block| block.segment.lba.is_some()) {
        return Err("64DD disk images are not supported (lba in spec)".into());
    }
    let startup = object_path(startup, None)?;
    let segments = ordered_segments(spec)?;
    let (boot, rest) = segments.split_first().ok_or("wave has no segments")?;
    let boot_name = symbol(boot.name.ok_or("BOOT segment has no name")?)?;
    let entry = symbol(boot.segment.entry.ok_or("BOOT segment needs an entry")?)?;
    let stack = stack_expression(boot.segment.stack.ok_or("BOOT segment needs a stack")?)?;
    // IPL3 starts the copy at the ROM header's entry address. Keep the existing
    // layout for nearby BOOT addresses and put startup just before a distant BOOT.
    let startup_address = match boot.segment.placement {
        Some(Placement::Address(address)) if address >= STARTUP_ADDRESS + BOOT_LOAD_SIZE => {
            address - STARTUP_SPACE
        }
        _ => STARTUP_ADDRESS,
    };

    let mut script = format!(
        "ENTRY(_start)\n\nSECTIONS\n{{\n\
         {i}_BootEntry = {entry};\n{i}_BootStack = {stack};\n\
         {i}_BootBssStart = _{boot_name}SegmentBssStart;\n\
         {i}_BootBssEnd = _{boot_name}SegmentBssEnd;\n\
         {i}_RomStart = 0x{ROM_START:x};\n\n\
         {i}.startup 0x{startup_address:08x} : AT(_RomStart)\n\
         {i}{{\n{i}{i}\"{startup}\"(.text .text.*)\n{i}}}\n\
         {i}ASSERT(_start == ADDR(.startup), \"_start must begin startup.o's text\")\n\
         {i}_rom = ALIGN(_RomStart + SIZEOF(.startup), 16);\n",
        i = "  ",
    );

    let mut sections = vec![OutputSection {
        name: ".startup".into(),
        bss: false,
        slot: None,
    }];
    let mut used_inputs = HashSet::from([startup]);
    let mut placed = HashMap::new();
    let mut raw_assembly = String::new();
    let raw_object = object_path(raw_object, None)?;
    for (index, block) in segments.iter().enumerate() {
        let name = symbol(block.name.ok_or("segment has no name")?)?;
        let flags = block.segment.flags.unwrap_or_default();
        let is_boot = index == 0;
        let align = block.segment.align.unwrap_or(16);
        if align < 16 || !align.is_power_of_two() {
            return Err(format!(
                "{name}: alignment must be a power of two of at least 16 bytes"
            ));
        }
        let raw = flags.is_empty() || flags == "RAW";
        if raw && !is_boot {
            if block.segment.placement.is_some() {
                return Err(format!("{name}: RAW segments have no RAM address"));
            }
            if block.includes.is_empty() {
                return Err(format!("{name}: no RAW files"));
            }
            let paths = block
                .includes
                .iter()
                .map(|include| object_path(include.name, root))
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
        if !flags.split_whitespace().any(|flag| flag == "OBJECT")
            || flags
                .split_whitespace()
                .any(|flag| flag != "OBJECT" && !(is_boot && flag == "BOOT"))
        {
            return Err(format!(
                "{name}: expected OBJECT or RAW. BOOT must also be OBJECT"
            ));
        }

        let (address, slot) = match block.segment.placement {
            Some(Placement::Address(address)) if address % align == 0 => {
                (format!("0x{address:08x}"), None)
            }
            Some(Placement::Address(_)) => {
                return Err(format!("{name}: address is not {align}-byte aligned"));
            }
            Some(Placement::Number(number)) if !is_boot && (0..=15).contains(&number) => {
                let address = number << 24;
                if address % align != 0 {
                    return Err(format!(
                        "{name}: numbered address is not {align}-byte aligned"
                    ));
                }
                (format!("0x{address:08x}"), Some(number))
            }
            Some(Placement::Number(_)) => return Err(format!("{name}: invalid segment number")),
            Some(Placement::After(target)) if !is_boot => {
                let target = symbol(target)?;
                let slot = placed.get(target).copied().ok_or_else(|| {
                    format!(
                        "{name}: after {target} must refer to an earlier OBJECT segment in the wave"
                    )
                })?;
                (format!("ALIGN(_{target}SegmentEnd, {align})"), slot)
            }
            Some(Placement::After(_)) => {
                return Err("BOOT cannot be placed after another segment".into());
            }
            None if is_boot => (
                format!("ALIGN(ADDR(.startup) + SIZEOF(.startup), {align})"),
                None,
            ),
            None => return Err(format!("{name}: expected address, number or after")),
        };
        if block.includes.is_empty() {
            return Err(format!("{name}: no object files"));
        }
        let mut inputs = Vec::new();
        for include in &block.includes {
            let path = object_path(include.name, root)?;
            if !used_inputs.insert(path.clone()) {
                return Err(format!("object file appears more than once: {path}"));
            }
            inputs.push(path);
        }
        // IMPORTANT: The boot code is loaded with .startup. A fixed boot address must leave
        // the same gap in ROM and RAM so the code lands where ld linked it.
        if is_boot
            && (align != 16 || matches!(block.segment.placement, Some(Placement::Address(_))))
        {
            writeln!(script, "  _rom = _RomStart + ({address} - ADDR(.startup));").unwrap();
        } else if !is_boot && align != 16 {
            writeln!(script, "  _rom = ALIGN(_rom, {align});").unwrap();
        }
        write_segment(&mut script, name, &address, &inputs);
        write_size_limit(&mut script, name, "", block.segment.maxsize);
        placed.insert(name, slot);
        sections.push(OutputSection {
            name: format!(".n64.{name}"),
            bss: false,
            slot,
        });
        sections.push(OutputSection {
            name: format!(".n64.{name}.bss"),
            bss: true,
            slot,
        });
    }

    writeln!(
        script,
        "\n  ASSERT(_{boot_name}SegmentStart >= ADDR(.startup) + SIZEOF(.startup), \"BOOT overlaps startup\")"
    ).unwrap();
    // IPL3 copies the first MiB. BSS is not stored in that copy because startup clears it.
    writeln!(
        script,
        "  ASSERT(_{boot_name}SegmentRomEnd <= _RomStart + {BOOT_LOAD_SIZE},\n    \"BOOT data exceeds the initial 1 MiB ROM load\")"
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
        "  ASSERT((_BootStack & 7) == 0, \"BOOT stack must be 8-byte aligned\")\n",
        "  ASSERT((_BootBssStart & 3) == 0 && (_BootBssEnd & 3) == 0, \"BOOT BSS must be word-aligned\")\n",
    ));
    if rest
        .iter()
        .any(|block| block.segment.entry.is_some() || block.segment.stack.is_some())
    {
        return Err("entry and stack are only supported on the BOOT segment".into());
    }
    script.push_str("  _RomEnd = _rom;\n  /DISCARD/ : { *(.eh_frame .MIPS.abiflags) }\n}\n");
    Ok(Layout {
        script,
        raw_assembly,
        sections,
    })
}

fn ordered_segments<'a>(spec: &'a Spec<'a>) -> Result<Vec<&'a Block<'a>>, String> {
    let mut waves = spec.blocks.iter().filter(|block| block.kind == Kind::Wave);
    let wave = waves.next().ok_or("linker script needs one wave")?;
    if waves.next().is_some() {
        return Err("linker script currently supports only one wave".into());
    }
    let mut names = HashSet::new();
    let mut segments = Vec::new();
    for include in &wave.includes {
        if !names.insert(include.name) {
            return Err(format!("segment appears twice in wave: {}", include.name));
        }
        let segment = spec
            .blocks
            .iter()
            .find(|block| block.kind == Kind::Segment && block.name == Some(include.name))
            .ok_or_else(|| format!("unknown segment: {}", include.name))?;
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
    let (boot_index, _) = boots.next().ok_or("wave needs a BOOT segment")?;
    if boots.next().is_some() {
        return Err("wave has more than one BOOT segment".into());
    }
    // IPL3 loads BOOT first even if the wave lists assets before it.
    // Preserve the relative order of every other segment.
    segments[..=boot_index].rotate_right(1);
    Ok(segments)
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

fn stack_expression(value: &str) -> Result<String, String> {
    if let Ok(address) = number(value) {
        return Ok(format!("0x{address:x}"));
    }
    match value.split_once('+') {
        Some((base, offset)) => Ok(format!(
            "{} + 0x{:x}",
            symbol(base.trim())?,
            number(offset.trim())?
        )),
        None => Ok(symbol(value)?.to_owned()),
    }
}

fn object_path(path: &str, root: Option<&str>) -> Result<String, String> {
    let path = if path.contains("$(ROOT)") {
        let root = root
            .filter(|root| !root.is_empty())
            .ok_or("ROOT is not set; source init_n64_env.sh before emitting the linker script")?;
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

fn write_segment(script: &mut String, name: &str, address: &str, inputs: &[String]) {
    let sym = format!("_{name}Segment");
    let section = format!(".n64.{name}");
    writeln!(
        script,
        "\n  {sym}RomStart = _rom;\n  {section} {address} : AT(_rom)\n  {{"
    )
    .unwrap();
    writeln!(script, "    {sym}Start = .;\n    {sym}TextStart = .;").unwrap();
    write_inputs(script, inputs, ".text .text.*");
    writeln!(script, "    {sym}TextEnd = .;\n    {sym}DataStart = .;").unwrap();
    for pattern in [".data .data.*", ".rodata .rodata.*", ".sdata .sdata.*"] {
        write_inputs(script, inputs, pattern);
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
