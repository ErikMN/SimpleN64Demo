// Checks the linked MIPS ELF before it becomes a ROM.
// Verifies that allocated sections match the spec, fit in memory, and only overlap when allowed.

use std::ops::Range;

const SECTION_HEADER_SIZE: usize = 40;
const SHF_ALLOC: u32 = 2;
const SHT_PROGBITS: u32 = 1;
const SHT_NOBITS: u32 = 8;
pub(crate) const MAX_RDRAM: u32 = 8 * 1024 * 1024;

pub struct OutputSection {
    pub name: String,
    pub bss: bool,
    pub slot: Option<u32>,
}

pub fn entry_address(elf: &[u8]) -> Result<u32, String> {
    field32(elf, 24)
}

#[derive(Clone, Copy)]
pub enum RamOverlap {
    Reject,
    Warn,
    Ignore,
}

// Report a startup conflict even for measurement links that ignore RAM overlaps.
pub fn validate(
    elf: &[u8],
    expected: &[OutputSection],
    overlap: RamOverlap,
) -> Result<bool, String> {
    let (headers, names) = section_table(elf)?;
    let mut ranges: Vec<(&str, Range<u32>)> = Vec::new();
    let mut startup_overlaps = false;
    for header in headers.as_chunks::<SECTION_HEADER_SIZE>().0 {
        let flags = field32(header, 8)?;
        let size = field32(header, 20)?;
        if flags & SHF_ALLOC == 0 || size == 0 {
            continue;
        }
        let name = section_name(header, names)?;
        let section = expected
            .iter()
            .find(|section| section.name == name)
            .ok_or_else(|| {
                format!("unsupported allocated ELF section {name:?} (not in the spec layout)")
            })?;
        let section_type = field32(header, 4)?;
        if section.bss {
            if section_type != SHT_NOBITS {
                return Err(format!("{name}: expected RAM-only BSS, found data"));
            }
        } else {
            if section_type != SHT_PROGBITS {
                return Err(format!("{name}: expected initialized bytes"));
            }
            slice(elf, field32(header, 16)? as usize, size as usize)?;
        }

        let address = field32(header, 12)?;
        let range = memory_range(address, size, section.slot)
            .ok_or_else(|| format!("{name}: unsupported address range at {address:#010x}"))?;
        // NOTE: A numbered segment is an RSP slot, not a physical RAM address.
        // A demo can load different ROM assets into that slot at different times.
        if section.slot.is_some() {
            continue;
        }
        for (other, used) in &ranges {
            if range.start < used.end && used.start < range.end {
                startup_overlaps |= name == ".startup" || *other == ".startup";
                if matches!(overlap, RamOverlap::Ignore) {
                    continue;
                }
                let message = format!(
                    "memory overlap: {name} and {other} at {:#010x}",
                    range.start.max(used.start)
                );
                if matches!(overlap, RamOverlap::Reject) {
                    return Err(message);
                }
                eprintln!("n64rom: warning: {message}");
            }
        }
        ranges.push((name, range));
    }
    Ok(startup_overlaps)
}

fn section_table(elf: &[u8]) -> Result<(&[u8], &[u8]), String> {
    let bad_header = "invalid ELF32 MIPS section table";
    if elf.get(..7) != Some(b"\x7fELF\x01\x02\x01") || field16(elf, 18)? != 8 {
        return Err("expected a big-endian ELF32 MIPS executable".into());
    }
    let table = field32(elf, 32)? as usize;
    let entry_size = field16(elf, 46)? as usize;
    let count = field16(elf, 48)? as usize;
    let name_table_index = field16(elf, 50)? as usize;
    if entry_size != SECTION_HEADER_SIZE || count == 0 || name_table_index >= count {
        return Err(bad_header.into());
    }
    let headers = slice(elf, table, count * SECTION_HEADER_SIZE)?;
    let names = &headers[name_table_index * entry_size..][..entry_size];
    let names = slice(
        elf,
        field32(names, 16)? as usize,
        field32(names, 20)? as usize,
    )?;

    Ok((headers, names))
}

fn section_name<'a>(header: &[u8], names: &'a [u8]) -> Result<&'a str, String> {
    let bad_header = "invalid ELF32 MIPS section table";
    let name = names
        .get(field32(header, 0)? as usize..)
        .ok_or(bad_header)?;
    let end = name.iter().position(|&byte| byte == 0).ok_or(bad_header)?;
    std::str::from_utf8(&name[..end]).map_err(|_| bad_header.into())
}

// Only claim an object has no matching bytes when its section table can be read.
// Unrecognized formats are left to the linker without changing their alignment.
pub fn initialized_sections_are_empty(elf: &[u8], prefixes: &[&str]) -> Result<bool, String> {
    let (headers, names) = section_table(elf)?;
    for header in headers.as_chunks::<SECTION_HEADER_SIZE>().0 {
        if field32(header, 20)? == 0 {
            continue;
        }
        let name = section_name(header, names)?;
        if prefixes.iter().any(|prefix| {
            name == *prefix
                || name
                    .strip_prefix(prefix)
                    .is_some_and(|suffix| suffix.starts_with('.'))
        }) {
            return Ok(false);
        }
    }
    Ok(true)
}

fn memory_range(start: u32, size: u32, slot: Option<u32>) -> Option<Range<u32>> {
    if let Some(slot) = slot {
        let end = start.checked_add(size)?;
        // A numbered segment, including one placed with after, must stay in its assigned slot.
        return (start >> 24 == slot && (end - 1) >> 24 == slot).then_some(start..end);
    }
    rdram_range(start, size)
}

pub(crate) fn rdram_range(start: u32, size: u32) -> Option<Range<u32>> {
    let end = start.checked_add(size)?;
    // IMPORTANT: KSEG0 and KSEG1 are cached and uncached views of the same memory.
    // Compare physical offsets so overlap checks catch aliases too.
    let base = match start {
        0x8000_0000..=0x9fff_ffff => 0x8000_0000,
        0xa000_0000..=0xbfff_ffff => 0xa000_0000,
        _ => return None,
    };
    (end <= base + MAX_RDRAM).then_some((start - base)..(end - base))
}

fn slice(bytes: &[u8], start: usize, len: usize) -> Result<&[u8], String> {
    let end = start.checked_add(len).ok_or("invalid ELF offset")?;
    bytes
        .get(start..end)
        .ok_or_else(|| "truncated ELF section data".into())
}

fn field16(bytes: &[u8], offset: usize) -> Result<u16, String> {
    Ok(u16::from_be_bytes(
        slice(bytes, offset, 2)?.try_into().unwrap(),
    ))
}

fn field32(bytes: &[u8], offset: usize) -> Result<u32, String> {
    Ok(u32::from_be_bytes(
        slice(bytes, offset, 4)?.try_into().unwrap(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Minimal big-endian ELF section table with one initialized section and one BSS section.
    fn fixture(bss_address: u32) -> Vec<u8> {
        let header_size = 52;
        let names_offset = header_size + 4 * SECTION_HEADER_SIZE;
        let names = b"\0.n64.main\0.n64.other.bss\0";
        let data_offset = names_offset + names.len();
        let mut bytes = vec![0; data_offset + 16];
        bytes[..7].copy_from_slice(b"\x7fELF\x01\x02\x01");
        bytes[18..20].copy_from_slice(&8_u16.to_be_bytes());
        bytes[32..36].copy_from_slice(&(header_size as u32).to_be_bytes());
        bytes[46..48].copy_from_slice(&(SECTION_HEADER_SIZE as u16).to_be_bytes());
        bytes[48..50].copy_from_slice(&4_u16.to_be_bytes());
        bytes[50..52].copy_from_slice(&1_u16.to_be_bytes());
        let names_header = header_size + SECTION_HEADER_SIZE;
        bytes[names_header + 16..names_header + 20]
            .copy_from_slice(&(names_offset as u32).to_be_bytes());
        bytes[names_header + 20..names_header + 24]
            .copy_from_slice(&(names.len() as u32).to_be_bytes());
        for (index, fields) in [
            [
                1,
                SHT_PROGBITS,
                SHF_ALLOC,
                0x8000_0440,
                data_offset as u32,
                16,
            ],
            [11, SHT_NOBITS, SHF_ALLOC, bss_address, 0, 16],
        ]
        .into_iter()
        .enumerate()
        {
            let start = header_size + (index + 2) * SECTION_HEADER_SIZE;
            for (field, value) in fields.into_iter().enumerate() {
                let offset = start + field * 4;
                bytes[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
            }
        }
        bytes[names_offset..data_offset].copy_from_slice(names);
        bytes
    }

    fn demo_layout() -> [OutputSection; 2] {
        [
            OutputSection {
                name: ".n64.main".into(),
                bss: false,
                slot: None,
            },
            OutputSection {
                name: ".n64.other.bss".into(),
                bss: true,
                slot: None,
            },
        ]
    }

    #[test]
    fn rejects_allocated_sections_not_in_the_layout() {
        let sections = demo_layout();
        let error =
            validate(&fixture(0x8000_0450), &sections[1..], RamOverlap::Ignore).unwrap_err();
        assert!(error.contains("unsupported allocated ELF section \".n64.main\""));
    }

    #[test]
    fn checks_overlap_including_bss_but_allows_adjacent_sections() {
        let sections = demo_layout();
        assert!(validate(&fixture(0x8000_0450), &sections, RamOverlap::Reject).is_ok());
        for address in [0x8000_0440, 0xa000_0440] {
            let error = validate(&fixture(address), &sections, RamOverlap::Reject).unwrap_err();
            assert!(error.contains("memory overlap"));
        }
    }

    #[test]
    fn permits_separate_assets_to_share_a_numbered_slot() {
        let address: u32 = 0x0300_0000;
        let mut bytes = fixture(address);
        let main_address = 52 + 2 * SECTION_HEADER_SIZE + 12;
        bytes[main_address..main_address + 4].copy_from_slice(&address.to_be_bytes());
        let mut layout = demo_layout();
        layout.iter_mut().for_each(|section| section.slot = Some(3));
        assert!(validate(&bytes, &layout, RamOverlap::Reject).is_ok());
    }

    #[test]
    fn cached_and_uncached_addresses_map_to_the_same_ram() {
        assert_eq!(
            memory_range(0x8000_0440, 64, None),
            memory_range(0xa000_0440, 64, None)
        );
    }

    #[test]
    fn refuses_ranges_that_cross_an_address_space_boundary() {
        assert!(memory_range(0x01ff_fffc, 8, Some(1)).is_none());
    }

    #[test]
    fn refuses_entire_range_in_the_wrong_rsp_slot() {
        assert!(memory_range(0x0400_0000, 16, Some(3)).is_none());
        assert_eq!(
            memory_range(0x0300_0000, 16, Some(3)),
            Some(0x0300_0000..0x0300_0010),
        );
    }

    #[test]
    fn refuses_cpu_ranges_past_expanded_rdram() {
        for base in [0x8000_0000, 0xa000_0000] {
            let last_word = base + MAX_RDRAM - 4;
            assert_eq!(
                memory_range(last_word, 4, None),
                Some(MAX_RDRAM - 4..MAX_RDRAM)
            );
            assert!(memory_range(last_word, 8, None).is_none());
            assert!(memory_range(base + MAX_RDRAM, 4, None).is_none());
        }
    }
}
