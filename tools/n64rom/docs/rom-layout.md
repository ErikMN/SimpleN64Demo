# ROM layout notes

Read this when changing the linker script, startup code, or ROM writer.

## From spec to ROM

The C preprocessor expands macros and includes. The parser reads the resulting spec and keeps the
original file and line for errors. The linker code turns each wave into a GNU ld script and assembles
startup and any RAW inputs. After the final link, n64rom checks the ELF, extracts the stored sections,
writes the ROM header and checksums, and publishes the ROM and debugger ELF files together.

## Linking stages

Not every build needs every stage. Only output from the final link can go into the ROM.

| Stage | What it decides | Used for ROM bytes? |
| --- | --- | --- |
| Wave measurement | Measures sizes and RAM addresses. Cross-wave addresses can be temporary. | No |
| Startup trial | Checks whether moving startup clears a collision, leaves room for BOOT, and links with real offsets. | No |
| Final link | Resolves real addresses and checks the chosen layout and RAM overlap policy. | Yes |

A measurement link can leave an ELF even if a linker assertion or relocation fails.
Its sizes and addresses describe a tentative layout, not a valid build.
Check the BOOT range before using it to size the ROM. If the measured layout suggests moving startup,
try the new location with the real wave symbols before committing to it.

For a multi-wave spec, `n64rom` measures each wave in spec order. As it measures a wave, it assigns
ROM offsets to any segments it has not seen before. Later waves reuse those offsets.

Once all offsets are known, `n64rom` links each wave separately so overlays can reuse symbol names.
Shared segments must have the same RAM layout and ROM bytes in every wave that includes them.
Cross-wave references use the generated segment symbols.

## What lives in ROM and RAM

### What happens when the N64 boots

The linker sets the ELF entry point to `_start`, the first instruction of the generated startup code.
At build time, `n64rom` copies that address into the ROM header at offset `0x08`.

1. The 6102 boot code (IPL3) reads the startup address from the ROM header. It never reads the ELF.
2. IPL3 copies 1 MiB from ROM offset `0x1000` into RAM at that address, then jumps to it.
3. The generated startup code clears the BOOT segment's uninitialized data (BSS), sets the stack
   pointer, and jumps to the program's `entry` symbol from the spec.

### Where startup is placed

By default, startup runs at `0x80000400`. If the spec gives BOOT a fixed RAM address,
`n64rom` places the 64-byte startup routine immediately before BOOT. This is called compact startup.
It avoids a gap between startup and BOOT in the initial copy.

The copy must include all initialized BOOT code and data. It must fit in physical RAM
without overwriting the boot parameters or the NMI buffer.

### What happens if startup overlaps another segment

If a linked section overlaps compact startup, `n64rom` checks whether moving startup to the
default location would still let the initial copy reach BOOT. It tries that location only
when there is room for startup before BOOT. For uncached BOOT addresses, the corresponding
default location is `0xa0000400`.

The builder moves startup only if every wave links with the final ROM offsets, the initialized
BOOT data fits in the copy, and startup no longer overlaps another section. Otherwise, it keeps
compact startup and applies the requested RAM overlap policy. All waves use the same startup address.

### How segments are ordered in ROM

BOOT is the first segment after startup, even if a wave lists it later.
The remaining segments appear in the order the waves first include them.
The ROM stores each shared segment only once.

`_RomEnd` points just past the last stored byte, before cartridge padding.
Appending a wave that uses only previously placed segments leaves `_RomEnd` unchanged.
Inserting a wave earlier can change the order of the segments and the padding between them,
even if the wave introduces no new segments.

### Segment addresses and sizes

- A segment's RAM address is not generally its ROM offset. The plain demo uses
  `_staticSegmentRomStart` to copy data from the cartridge and `_codeSegmentEnd` to find room for it in RAM.
- RAW segments contain bytes copied from files in the spec. They have ROM offsets, not RAM addresses.
  The two ROM symbols enclose the asset bytes, not the padding before the next segment.
- BSS has an address and size in RAM but no ROM payload. Include it in overlap checks.
  The startup code clears only the BOOT segment's BSS and must work when that range is empty.
  The entry must be word-aligned and inside BOOT text.
  The stack must be 8-byte aligned in cached or uncached RAM. It may start at the end of RAM because it grows downward.
- CPU sections must fit within 8 MiB of RAM, the limit with an Expansion Pak.
  A console without one has 4 MiB. Numbered RSP segments use separate addresses.
- Check the linked ELF before extracting bytes. GNU ld can place unlisted sections in the ELF,
  but objcopy extracts only the sections requested by the ROM builder. Reject unhandled allocated sections.

For example, a small spec with 16 bytes of initialized BOOT data, 16 bytes of BOOT BSS, and a
four-byte RAW asset can produce this layout. Each range stops just before the address on the right.

| Section | RAM addresses | ROM offsets |
| --- | --- | --- |
| Startup | `0x80000400..0x80000440` | `0x1000..0x1040` |
| BOOT code and data | `0x80000440..0x80000450` | `0x1040..0x1050` |
| BOOT BSS | `0x80000450..0x80000460` | None |
| RAW asset | None | `0x1050..0x1054` |

The program can use these linker symbols to locate the stored data.

| Symbol | Value in this example | Meaning |
| --- | --- | --- |
| `_RomStart` | `0x1040` | First byte of the BOOT segment, after startup |
| `_RomEnd` | `0x1054` | First byte past the stored data |
| `_RomSize` | `0x1054` | Size from the beginning of the file, including the header and startup |

Cartridge padding does not change any of these values.

## Inspect the actual build

`emit-linker-script` shows the placement rules for a single wave without linking it.
It cannot measure startup conflicts or detect that an object's initialized sections are all empty.
It therefore shows compact startup and leaves normal input alignment in place.

Use `-m` on the actual build to see the final GNU ld map. Inspect the resulting ELF with
`mips64-elf-objdump -h` for section addresses and `mips64-elf-nm` for symbols such as `_RomEnd`.
For a layout change, build both demos, check the ELF and ROM offsets, then boot the ROMs.
A successful link does not prove that the game will run.

## References

- The [Nintendo makerom manual][makerom] describes the original spec syntax, segments, and waves.
  It documents the IRIX tool, not every behavior of the Windows KMC MILD executable.
- The [GNU ld load-address documentation][ld] explains how `AT(...)` separates an output section's RAM address
  from its load address.
- The [GNU objcopy manual][objcopy] explains how to select ELF sections and extract their bytes into a raw binary.

See the [boot data source in the README](../README.md#sources) for the installer's `boot.6102`.

[makerom]: https://ultra64.ca/files/documentation/online-manuals/man/n64man/tools/makerom.html
[ld]: https://sourceware.org/binutils/docs/ld/Output-Section-LMA.html
[objcopy]: https://sourceware.org/binutils/docs/binutils/objcopy.html
