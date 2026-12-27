use std::collections::HashSet;
use std::fmt::Write as _;

use super::{Block, Kind, Placement, Spec, number};
use crate::elf::OutputSection;

const STARTUP_ADDRESS: u32 = 0x8000_0400;
const ROM_START: usize = crate::rom::CODE_START;

pub fn emit(spec: &Spec<'_>, root: Option<&str>) -> Result<String, String> {
    Ok(emit_with_startup(spec, root, "startup.o")?.script)
}

pub struct Layout {
    pub script: String,
    pub sections: Vec<OutputSection>,
}

pub fn emit_with_startup(
    spec: &Spec<'_>,
    root: Option<&str>,
    startup: &str,
) -> Result<Layout, String> {
    let startup = object_path(startup, None)?;
    let segments = ordered_segments(spec)?;
    let (boot, rest) = segments.split_first().ok_or("wave has no segments")?;
    let boot_name = symbol(boot.name.ok_or("BOOT segment has no name")?)?;
    let entry = symbol(boot.segment.entry.ok_or("BOOT segment needs an entry")?)?;
    let stack = stack_expression(boot.segment.stack.ok_or("BOOT segment needs a stack")?)?;

    let mut script = format!(
        "ENTRY(_start)\n\nSECTIONS\n{{\n\
         {i}_BootEntry = {entry};\n{i}_BootStack = {stack};\n\
         {i}_BootBssStart = _{boot_name}SegmentBssStart;\n\
         {i}_BootBssEnd = _{boot_name}SegmentBssEnd;\n\
         {i}_RomStart = 0x{ROM_START:x};\n\n\
         {i}.startup 0x{STARTUP_ADDRESS:08x} : AT(_RomStart)\n\
         {i}{{\n{i}{i}\"{startup}\"(.text .text.*)\n{i}}}\n\
         {i}ASSERT(_start == ADDR(.startup), \"_start must begin startup.o's text\")\n\
         {i}_rom = ALIGN(_RomStart + SIZEOF(.startup), 16);\n",
        i = "  ",
    );

    let mut sections = vec![OutputSection {
        name: ".startup".into(),
        bss: false,
        segmented: false,
    }];
    let mut used_inputs = HashSet::from([startup]);
    for (index, block) in segments.iter().enumerate() {
        let name = symbol(block.name.ok_or("segment has no name")?)?;
        let flags = block.segment.flags.unwrap_or_default();
        let is_boot = index == 0;
        if !flags.split_whitespace().any(|flag| flag == "OBJECT")
            || flags
                .split_whitespace()
                .any(|flag| flag != "OBJECT" && !(is_boot && flag == "BOOT"))
        {
            return Err(format!(
                "{name}: only OBJECT segments and one initial BOOT are supported"
            ));
        }

        let address = match block.segment.placement {
            Some(Placement::Address(address)) if address % 16 == 0 => format!("0x{address:08x}"),
            Some(Placement::Address(_)) => {
                return Err(format!("{name}: address is not 16-byte aligned"));
            }
            Some(Placement::Number(number)) if !is_boot && (0..=15).contains(&number) => {
                format!("0x{:08x}", number << 24)
            }
            Some(Placement::Number(_)) => return Err(format!("{name}: invalid segment number")),
            None if is_boot => "ALIGN(ADDR(.startup) + SIZEOF(.startup), 16)".into(),
            None => return Err(format!("{name}: expected address or number")),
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
        if is_boot && matches!(block.segment.placement, Some(Placement::Address(_))) {
            writeln!(script, "  _rom = _RomStart + ({address} - ADDR(.startup));").unwrap();
        }
        write_segment(&mut script, name, &address, &inputs);
        let segmented = matches!(block.segment.placement, Some(Placement::Number(_)));
        sections.push(OutputSection {
            name: format!(".n64.{name}"),
            bss: false,
            segmented,
        });
        sections.push(OutputSection {
            name: format!(".n64.{name}.bss"),
            bss: true,
            segmented,
        });
    }

    writeln!(
        script,
        "\n  ASSERT(_{boot_name}SegmentStart >= ADDR(.startup) + SIZEOF(.startup), \"BOOT overlaps startup\")"
    ).unwrap();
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
    Ok(Layout { script, sections })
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
    let boot = segments.first().ok_or("wave has no segments")?;
    if !boot
        .segment
        .flags
        .unwrap_or_default()
        .split_whitespace()
        .any(|flag| flag == "BOOT")
    {
        return Err("first segment in wave must have the BOOT flag".into());
    }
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

fn write_inputs(script: &mut String, inputs: &[String], pattern: &str) {
    for input in inputs {
        writeln!(script, "    \"{input}\"({pattern})").unwrap();
    }
}
