# ROM layout notes

Read this when changing the linker script, startup code, or ROM writer.

- The 6102 boot code is followed by our startup code at ROM offset `0x1000`.
  Startup loads at `0x80000400` unless the spec gives BOOT a fixed address.
  For fixed BOOT, startup loads just before it so the initial copy does not waste space on a gap.
  If linked sections actually overlap compact startup, the builder tries the default address.
  Choose the fallback only if it fits BOOT and clears the conflict.
  If neither address is clear, keep compact startup and apply the requested RAM overlap policy.
  All waves use the same choice. The standalone script command cannot measure section sizes
  and emits the compact layout for inspection.
  The ROM header uses the startup address from the linked ELF.
  The initialized BOOT data has to fit in the initial 1 MiB copy.
  The whole copy must fit in physical RAM without overwriting the boot parameters or the NMI buffer.
  BOOT goes before the other segments in the ROM even if a wave lists it later.
  The other segments keep their wave order.
- In a multi-wave spec, GNU ld links each wave separately so the overlays can reuse symbol names.
  The first link measures segment sizes and RAM addresses. It can defer a relocation overflow or stack
  check that depends on a cross-wave address. The final link resolves those addresses and checks them.
  The final link uses a common set of ROM offsets,
  assigned in order of first appearance. Shared segments must have the same RAM layout and ROM bytes
  in every wave that includes them. Cross-wave references use the generated segment symbols.
- `_RomEnd` points just past the last byte stored by the linker, before cartridge padding.
  Adding a wave that only uses existing segments does not move it.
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

For a layout change, build both demos and check the ELF with `mips64-elf-objdump -h`
and `mips64-elf-nm`. Check the startup entry, the ROM offsets, and the RAM-only sections.
Then boot the ROMs. A successful link does not prove that the game will run.

The [Nintendo makerom manual][makerom] describes the spec format.
The [GNU ld manual][ld] explains how `AT(...)` sets the load address.

[makerom]: https://ultra64.ca/files/documentation/online-manuals/man/n64man/tools/makerom.html
[ld]: https://sourceware.org/binutils/docs/ld/Output-Section-LMA.html
