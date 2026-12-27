# n64rom

`n64rom` turns compiled Nintendo 64 objects and a spec into a ROM and a linked ELF file.
The spec tells the tool which objects to link and where to put them in memory.
`n64rom` generates the startup code and linker script, runs the MIPS tools, and writes the ROM checksums.

## Build a ROM

The plain and NuSystem demos use `n64rom` automatically. From the repo root, run `make export-toolchain`
to install it for host builds, or `make docker-build-image` for Docker builds.
Then use the normal [demo build commands](../../README.md).

To call it directly, initialize the toolchain and compile the object files first.
Then run this from the demo directory:

```sh
n64rom build -s 9 -r demo.n64 -e demo.out spec
```

This supports the two demos in this repo. It is not a drop-in replacement for every Nintendo SDK example.

## Inspect the build inputs

Run these from the repo root. They need Rust 1.88 or later with Cargo, GNU Make, and the exported toolchain.
Both inspection and ROM builds use `mips64-elf-cpp` so they expand target-specific macros the same way.
Set `N64ROM_CPP` to use a different preprocessor.

```sh
make -C tools/n64rom inspect-spec
make --no-print-directory -C tools/n64rom emit-linker-script > /tmp/n64rom-demo.ld
make --no-print-directory -C tools/n64rom emit-startup > /tmp/n64rom-startup.s
```

`inspect-spec` lists each segment's objects, memory placement, and order in each wave.
The linker script tells GNU ld where data lives in RAM and where its bytes go in the ROM.
For example, the plain demo's Z-buffer takes up RAM but has no bytes stored in the ROM.

The spec commands default to the plain demo. To inspect NuSystem:

```sh
make -C tools/n64rom inspect-spec SPEC=SimpleN64DemoNusys/spec \
  INCLUDE_DIR=n64chain/N64_SDK/nintendo/n64kit/nusys/include
```

`emit-linker-script` takes the same overrides. Set `ROOT` if your SDK is not under `n64chain/N64_SDK/ultra`.
The normal ROM build removes its temporary linker script when it finishes.

## Work on the tool

```sh
make -C tools/n64rom build
make -C tools/n64rom test
make -C tools/n64rom install
```

The tests use the host `cpp` and do not need the SDK. Use `install` after changing the tool to update an existing host export.

See [ROM layout notes](docs/rom-layout.md) for what to check when changing the linker or ROM writer.
