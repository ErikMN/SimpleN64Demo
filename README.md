# SimpleN64Demo <img src="img/n64.svg" width="32" alt="N64 logo"/> <img src="img/linux-tux.svg" width="32" alt="Tux logo"/>

[![CI](https://github.com/ErikMN/SimpleN64Demo/actions/workflows/checks.yml/badge.svg?branch=main)](https://github.com/ErikMN/SimpleN64Demo/actions/workflows/checks.yml)

> **⚠️ IMPORTANT:** These demo applications are **not affiliated** with Nintendo. ⚠️\
> **THEY ARE FOR EDUCATIONAL PURPOSES ONLY.**

## What is this?

Set up a **Nintendo 64** development toolchain on modern Linux and build two playable demos,
one with **libultra** and one with **NuSystem**.

Both demos use **[`n64rom`](tools/n64rom/README.md)**, a modern ROM builder for existing Nintendo SDK spec files.\
It provides `mild` and `makemask` commands for existing SDK Makefiles.\
The [SDK demo example](tools/n64rom/README.md#try-an-sdk-makefile) shows how to select the Linux compiler and linker
and pass the required compiler flags without editing the Makefile.

```text
├── SimpleN64Demo       // Demo using libultra
└── SimpleN64DemoNusys  // Demo using NuSystem abstraction layer
```

<img src="img/screenshot1.png" width="400" alt="N64 demo"/>

Both demos read the controller in port 1 and show button messages and model coordinates on screen:

- **Stick:** move the model. **A / B:** roll or pitch it. **Z:** spin it.
- **L / R:** bring the model closer or move it farther away. **Start:** reverse rotation and zoom directions.
- **C-down:** switch between cube and square. **C-up:** reset the model and its position.
- **C-left / C-right:** set fast or normal speed.

## 🔨 Setup toolchain and SDK

Choose one setup path:

- **Build directly on Linux (recommended):** Run `make export-toolchain` to put the toolchain in `n64chain/`.\
  Docker or Podman prepares the tools. You build the demos and run the emulator directly on Linux.
- **Build inside a container:** Run `make docker-build-image` to create the image used by the container demo targets.\
  The toolchain stays in the image rather than being exported to `n64chain/`.

### Build directly on Linux with an exported toolchain

From the repo root, run `make export-toolchain` with Docker or `make export-toolchain CONTAINER_RUNTIME=podman` with Podman.\
Then pick a demo to build and run:

- `make build-libultra-demo` for the libultra demo.
- `make build-nusys-demo` for the NuSystem demo.

If you already exported the toolchain before it included `n64rom`, run `make export-toolchain` once to add it.

On x86-64 Linux, update Gopher64 in an existing host toolchain without rebuilding it:

```bash
make update-gopher64
```

To run Make directly, run these from the repo root in the same terminal:

```bash
source tools/init_n64_env.sh
make -C SimpleN64Demo run
```

### Build in a container

Docker is the default. To use Podman, run Make without `sudo` and add
`CONTAINER_RUNTIME=podman` to each container command. The target names stay the same.

From the repo root, build the image before running a demo. If you switch runtimes,
build it again with the runtime you switched to. Docker and Podman keep separate images.

```bash
make docker-build-image                            # Docker
make docker-build-image CONTAINER_RUNTIME=podman   # Podman
```

Then pick a demo to build and run:

- `make docker-build-libultra-demo` builds `SimpleN64Demo/SimpleN64Demo.n64`.
- `make docker-build-nusys-demo` builds `SimpleN64DemoNusys/SimpleN64DemoNusys.n64`.

After editing a demo, rerun its target. Rebuild the image only if `oci/Dockerfile`
or a file it copies has changed.

If the emulator cannot open a window in the container, open the ROM in an emulator on the host.

When the Gopher64 version changes, rerun `make docker-build-image`.
The image installs Gopher64 separately, so a version bump can reuse the cached cross-compiler build.

To open a shell in a new container, run `make docker-shell`.

### [OPTIONAL] Building toolchain natively on host

The [cross-compiler script](tools/build-cross-compiler.sh) builds Binutils 2.34 and GCC 10.1 with the O32 runtime.\
It uses your installed GNU Make. The target settings follow the [original n64chain build](https://github.com/tj90241/n64chain/blob/4271171/tools/build-posix64-toolchain.sh),
but setup does not clone that repository or build its homebrew tools.

**⚠️ NOTE: This might not work on modern distros with new versions of GCC.**

For Debian/Ubuntu/Fedora run:

```bash
make deps
```

For other Linux distributions you will have to install the dependencies manually.\
Look in the package list for Debian or Fedora to get an idea of what is needed.

Then directly run:

Direct setup also needs Rust 1.88 or later with Cargo, plus `curl` for the boot data download.

```bash
./tools/setup_n64_toolchain.sh
```

This will take a while (the n64chain will take about 1GB of disk space when done).\
After that just source the init script like so (this will be done automatically in VSCodes integrated terminal):

```bash
source tools/init_n64_env.sh
```

## Problems

If the assembler cannot find `libopcodes-2.34.so`, load the toolchain environment before building.
From the repo root, run:

```bash
source tools/init_n64_env.sh
```

Then run your build in the same terminal. Both host demo targets load this environment for you.
If the error persists, check that `libopcodes-2.34.so` is present in `n64chain/`.

## Upload a ROM to a 64drive

Install [g64drive](https://github.com/rasky/g64drive) and connect the 64drive to the PC by USB.
Switch the N64 off, then run this from the repository root with a ROM you have already built:

```sh
tools/64drive-upload.sh --console-off SimpleN64Demo/SimpleN64Demo.n64
```

If `g64drive` is not on your `PATH`, set `G64DRIVE` to the executable's path.
The script writes to cartridge RAM and reads back the ROM to check the transfer.
It does not change saves or firmware.
After it reports a match, leave USB connected and switch the N64 on to test the ROM.

## Emulators

[gopher64](https://github.com/gopher64/gopher64) is included when setting up the n64chain.

[Cen64](https://github.com/n64dev/cen64) is also included when setting up the n64chain.

A useful alias for running cen64 with multithread support:

```bash
alias cen64mt="cen64 -multithread -noaudio $N64_TOOL_CHAIN/tools/bin"
```

More emulators [here](https://n64.dev/#emulators).

## Debugging using VS Code and GDB

The included VS Code configuration lets you debug the libultra demo in CEN64.

### Prerequisites

- [Visual Studio Code](https://code.visualstudio.com/)
- [C/C++ Extension Pack](https://marketplace.visualstudio.com/items?itemName=ms-vscode.cpptools-extension-pack)
- `gdb-multiarch` (GNU Debugger with support for multiple architectures)

Open the repository folder in VS Code. From a terminal at the repository root, run:

```bash
source tools/init_n64_env.sh
make -C SimpleN64Demo debug
```

This builds the demo and starts the CEN64 GDB server on port 8080.
Set a breakpoint in the source, then press **F5** in VS Code to connect and run the demo.
GDB pauses when execution reaches the breakpoint.

Normal builds include source-level debug information in the `.out` file that VS Code uses.
If you last built with `FINAL=YES`, run `make -C SimpleN64Demo clean` before rebuilding for debugging.

⚠️ Keep CEN64's video window enabled and block access to port 8080 from other machines.
CEN64 can listen on all network interfaces even though the debug command says `localhost`.

## ⭐ Useful links

Developing software for the N64 can be challenging. Here are some useful links to help you get started.

[Awesome N64 Development](https://n64.dev/)

[Nintendo 64 Development Resource](https://ultra64.ca/)

[Nintendo 64 Online Manuals](https://ultra64.ca/files/documentation/online-manuals/man-v5-2/allman52/)

[Nintendo 64 Architecture](https://www.copetti.org/writings/consoles/nintendo-64)

[Debugging Nintendo 64 ROMs with GDB and Cen64](https://www.youtube.com/watch?v=IPiZqg-2CrA)

[Wavefront OBJ model converter](https://github.com/n64dev/objn64)

[Nintendo 64 Programming notes](https://badd10de.dev/notes/n64-programming.html)

[Nintendo 64 modern SDK](https://crashoveride95.github.io/modernsdk/)

[n64chain](https://github.com/tj90241/n64chain)

[Nintendo 64 homebrew demo & tutorial](https://github.com/jsdf/n64-sdk-demo)
