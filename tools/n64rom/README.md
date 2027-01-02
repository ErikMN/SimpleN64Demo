# n64rom

`n64rom` is a Linux replacement for the Nintendo 64 SDK's `mild.exe` and `makemask.exe` tools.
A spec file tells it which compiled objects and assets to include and where to place them.
`n64rom` generates the startup code and linker script, then runs the MIPS tools.
It writes the ROM with its checksums and a separate ELF file for debugging.

Run `n64rom --help` for the command list or `n64rom build --help` for build options.

## Build a ROM

The plain and NuSystem demos use `n64rom` automatically. From the repo root, run `make export-toolchain`
to install it for host builds, or `make docker-build-image` for container builds.
Then use the normal [demo build commands](../../README.md).

To call it directly on Linux, first load the exported toolchain from the repo root:

```sh
source ./tools/init_n64_env.sh
```

In the same terminal, go to the directory with your spec and compiled object files, then run:

```sh
n64rom build -r demo.n64 -e demo.out spec
```

Run `demo.n64` in an emulator or on your N64. Open `demo.out` in GDB to debug the program.

## What goes in a spec?

This spec puts `boot.o` in a segment named `boot`.
The `entry boot` directive selects the function or assembly label where the program begins.
The startup code sets up the stack and jumps there without setting a return address.
The `boot` function must never return. The [plain demo](../../SimpleN64Demo/main.c#L60-L69)
starts a thread and then stays in an infinite loop.

The wave lists which segments to link together. This one includes only the BOOT segment.

```c
beginseg
    name "boot"
    flags BOOT OBJECT
    include "boot.o"
    entry boot         // Start the program here after startup.
    stack 0x80020000    /* Initial stack pointer in RAM. */
endseg

beginwave
    name "demo"
    include "boot"
endwave
```

Save this file as `spec`. If your `boot` function is in `boot.c`, compile it in the same directory
for the VR4300 using the 32-bit ABI. Use `-G 0` to disable small-data addressing because the generated
startup code does not initialize the MIPS global pointer register (`$gp`).

```sh
mips64-elf-gcc -mabi=32 -march=vr4300 -G 0 -c boot.c -o boot.o
n64rom build -r demo.n64 -e demo.out spec
```

MILD also accepts `flags BOOT` as shorthand for `flags BOOT OBJECT`.
The `align` directive accepts powers of two starting at 4. A request for 4 or 8 bytes
keeps the normal 16-byte segment alignment. Fixed addresses must still meet that alignment.

## Try an SDK Makefile

All five names below run the same executable. The name used to invoke it selects the command-line interface.

| Executable name | What it does |
| --- | --- |
| `n64rom` | Runs a subcommand such as `build` or `inspect-spec` |
| `mild` or `mild.exe` | Builds a ROM and ELF using MILD options |
| `makemask` or `makemask.exe` | Prepares an existing ROM and updates its checksums |

Use a separate directory for the compatibility names so you do not overwrite existing tools.
Load the toolchain first by running `source ./tools/init_n64_env.sh` from the repo root.
Then run these commands from a copy of the SDK's `ultra/usr/src/pr/demos/onetri` directory:

```sh
compat=$(mktemp -d)
ln -s "$(command -v n64rom)" "$compat/mild"
ln -s "$(command -v n64rom)" "$compat/makemask"
sdk_flags="-c -I$ROOT/usr/include -D_MIPS_SZLONG=32 -D_MIPS_SZINT=32 \
-D_LANGUAGE_C -D_ULTRA64 -D__EXTENSIONS__ -mabi=32 -march=vr4300 -mtune=vr4300"
PATH="$compat:$PATH" make FINAL=YES CC=mips64-elf-gcc LD=mips64-elf-ld \
  MAKEROM=mild GCCFLAG="$sdk_flags"
```

The compiler and ABI overrides let the original SDK Makefile run with the Linux cross-toolchain.
They do not change the SDK files.

The `mild` entry point accepts the common ROM build options, including `-m` for a linker map.
Without `-e`, it appends `.out` to the first wave name and writes the ELF in the current directory.
For example, a wave named `simple` produces `simple.out` even if the ROM has a different name.

Overlays can share RAM when the program loads them at different times.
Like KMC MILD, `mild` warns about overlapping RAM addresses and continues the build.
Use `mild -w` to suppress these warnings. MILD accepts `-o` for compatibility and ignores it.
The native `n64rom build` command rejects overlaps by default. Use `n64rom build -o` to allow them.

The `makemask` entry point accepts big-endian ROMs with the installed `boot.6102` or the original
MILD 1.01 boot code. It uses `sha256sum` to identify the original boot code before replacing it with
`boot.6102`. It pads short ROMs with `0xff` to at least `0x101008` bytes, then updates the checksums.
Both steps match MAKEMASK 2.02. Unknown boot images are rejected.

Use `n64rom fix-header` to update only the checksum words. It requires the installed boot code
and a file of at least `0x101000` bytes. New ROMs from `n64rom` already have valid checksums.

## Compatibility

`n64rom` supports OBJECT and RAW segments. A multi-wave spec produces one ROM and a separate ELF for each wave.
The wave names become filenames beside the `-e` file.
The `-e` file is a copy of the first wave's ELF. All waves must share the same BOOT segment.
64DD and some legacy options are not supported.

### Comparison with the original tools

The comparison used `n64rom` at commit `e0cc604`, MILD 1.01 and MAKEMASK 2.02.
The SDK copy had been adapted for Linux and included placeholder audio assets.
Both builds used the same compiled objects for each of the 84 ROM pairs.
The boot code matched in every pair, and all ROMs passed checksum verification.
None of the pairs were byte-for-byte identical.

### Hardware tests

Tests on a PAL N64 using a 64drive confirmed that the project demos boot and respond to controls.
A separate test build played audio, and Todde64 rendered its title screen and interactive 3D scene.

The SDK `overlay` demo rendered its textured overlay, confirming multi-wave ROM layout and loading on hardware.
The NuSystem `nu0` demo also rendered correctly.
`nu1`, `nu2` and `nuoverlay` initially displayed blank screens.
The same `nu1` object code produced a white screen with both n64rom and the original MILD 1.01 and MAKEMASK 2.02.
With the debug console task and debug print removed, `nu1` rendered and responded to controls.
`nuoverlay` switched between its two overlays after removing the debug display tasks and adjusting task scheduling.
These tests used temporary SDK copies with PAL video mode selected. No changes were needed in n64rom.

CCBL needed its RAW font segment’s `after` directive removed and `-fno-toplevel-reorder` to preserve model pointers.
It rendered in CEN64 but still displayed a black screen on hardware.
The hardware failure remains unresolved. Audio in `nuoverlay` was not verified, and `nu2` was not retested.
A successful SDK build sweep verifies ROM structure, not whether every demo runs correctly on hardware.

### What does MILD stand for?

Nintendo's [sample Makefile](https://ultra64.ca/files/documentation/nintendo/Nintendo_64_Intro_to_the_N64.pdf#page=118)
sets `MAKEROM = mild` and describes `mild` as the ROM image creation tool.
The original PC SDK binary, `ultra/GCC/mipse/BIN/MILD.OUT`, contains this version banner:

```text
rom image link editor version 1.01 (gcc32) Copyright (c) 1997 Hudson/KMC
```

The SDK's `README.TXT` and `VERSION.TXT` in `ultra/GCC/mipse` explain how `mild` calls the
linker (`ld`). Neither file explains whether MILD stands for anything.

## Inspect the build inputs

Run these from the repo root. They need Rust 1.88 or later with Cargo, GNU Make, and the exported toolchain.
Both inspection and ROM builds use `mips64-elf-cpp` so they expand target-specific macros the same way.
Spec errors identify the source file and line, including directives from headers.
Set `N64ROM_CPP` to use a different preprocessor.

```sh
make -C tools/n64rom inspect-spec
make --no-print-directory -C tools/n64rom emit-linker-script > /tmp/n64rom-demo.ld
make --no-print-directory -C tools/n64rom emit-startup > /tmp/n64rom-startup.s
```

`inspect-spec` shows the segments and waves in source order after preprocessing.
It lists the requested placement without checking the final layout. For example, a wave can list
an asset before BOOT, but the linker still places BOOT first.
Add `-m` to `n64rom build` to see the linker map with the final addresses and ROM offsets.

The linker script tells GNU ld where data lives in RAM and where its bytes go in the ROM.
For example, the plain demo's Z-buffer takes up RAM but has no bytes stored in the ROM.

The spec commands default to the plain demo. To inspect NuSystem:

```sh
make -C tools/n64rom inspect-spec SPEC=SimpleN64DemoNusys/spec \
  INCLUDE_DIR=n64chain/N64_SDK/nintendo/n64kit/nusys/include
```

`emit-linker-script` takes the same overrides and expects a single-wave spec.
Set `ROOT` if your SDK is not under `n64chain/N64_SDK/ultra`.
For a spec with RAW segments, `emit-raw` prints the assembly for `raw.o`.
The normal ROM build assembles this automatically and removes its temporary files when it finishes.

## Work on the tool

From the repo root, build and test the development binary:

```sh
make -C tools/n64rom build
make -C tools/n64rom test
```

By default, Cargo writes the binary to `tools/n64rom/target/debug/n64rom`.
The demo Makefiles still use the installed copy in `n64chain/tools/bin`.
After loading the exported toolchain, typing `n64rom` also runs that installed copy.

To try the development binary without installing it, first build the plain demo so its object files
are available. The tool normally looks for `boot.6102` beside its executable. Set `N64ROM_IPL3`
to use the installed boot file for this build:

```sh
source ./tools/init_n64_env.sh
make -C SimpleN64Demo
(
  cd SimpleN64Demo
  N64ROM_IPL3="$N64_ROOT/tools/bin/boot.6102" \
    ../tools/n64rom/target/debug/n64rom build -s 9 -r dev.n64 -e dev.out spec
)
```

Run `make -C tools/n64rom install` to build the release binary and update the existing host export.

Use `make -C tools/n64rom rustfmt` to format the Rust code, or `rustfmt-check` to check without editing.
Run `make -C tools/n64rom clippy` to lint the code and tests.

The default Rust tests use the host `cpp` and do not need the SDK.
Run the demo runner’s Python unit tests from the repo root:

```sh
python3 -m unittest discover -s tools/n64rom/tests
```

To run the ROM layout tests, load the exported toolchain so the assembler can find its shared libraries.
The tests use small fixtures instead of SDK demo files.
Run both commands from the repo root:

```sh
source ./tools/init_n64_env.sh
cargo test --manifest-path tools/n64rom/Cargo.toml --test rom_layout -- --ignored
```

### Test SDK compatibility

The runner needs Python 3.9 or later, Rust 1.88 or later with Cargo, GNU Make and an exported toolchain.
Run the full sweep from the repo root.

```sh
make -C tools/n64rom test-demos
```

This builds the current tool and tries the default Make target in each SDK directory with a spec.
It also builds both project demos. Builds run in temporary copies and do not launch an emulator.
Each directory gets one result, even if it has several spec variants.

Use `DEMO` to select paths containing a given string. The match is case-insensitive.
For example, this command selects `onetri`, `onetri-fpal` and `reboot/onetri`:

```sh
make -C tools/n64rom test-demos DEMO=onetri
```

To test with the [Linux build fixes](tests/sdk-linux.patch), use Git and run:

```sh
make -C tools/n64rom test-demos-linux
make -C tools/n64rom test-demos-linux DEMO=demos/overlay
```

The runner applies the patch only to its temporary SDK copy. It leaves the installed SDK unchanged.
The patch fixes build paths, filename case, and compiler and linker settings.
The runner also removes trailing DOS end-of-file markers from source and Makefiles in that copy.
The patch does not include SDK assets or generated files. Use `test-demos` for the unpatched SDK baseline.

Some demos need GCC's O32 runtime library (`libgcc.a`), which older exports do not include.
To test those demos, run `make export-toolchain` in a fresh checkout. Running it with an existing
toolchain refreshes only `n64rom`.

- **PASS:** A ROM survived Make and passed size, boot data, startup address, and checksum checks.
  The build must write a fresh MIPS ELF header with a matching entry address.
  The sweep does not validate the ELF section table or test debugger usability.
  The sweep remembers that entry even if a later build reuses the ELF name.
  The sweep does not boot ROMs.
- **ROM FAIL:** `n64rom` returned an error, or its final ROM did not pass validation.
- **LINK FAIL:** The linker reported an unresolved reference while building the ROM.
- **BUILD FAIL:** Something outside the ROM commands failed, such as a compiler error or missing SDK input.
- **SKIP / TIMEOUT:** No ROM was verified for this directory.

The command prints the path to `report.txt` and the per-demo logs.
Status colors appear only in the terminal. Set `NO_COLOR=1` to turn them off.
It exits nonzero unless every selected demo passes.

## Sources

Hudson/KMC MILD 1.01 and MAKEMASK 2.02 from the SDK are the original tools used in the comparison above. </br>
[spicy](https://github.com/trhodeos/spicy) is another compatibility reference, not a build dependency.

The installer fetches `boot.6102` from [trhodeos/makemask v0.2.2](https://github.com/trhodeos/makemask/releases/tag/v0.2.2)
and checks its SHA-256 hash. It uses only the boot data, not the `makemask` executable in that release.

See the [ROM layout notes](docs/rom-layout.md) for the SDK spec and GNU tool references used when changing the builder.
