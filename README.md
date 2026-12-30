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
  Docker or Podman prepares the tools. You build the demos directly on Linux.
- **Build inside a container:** Run `make docker-build-image` to create the image used by the container demo targets.\
  The toolchain stays in the image rather than being exported to `n64chain/`.

### Build directly on Linux with an exported toolchain

From the repo root, run `make export-toolchain` with Docker or `make export-toolchain CONTAINER_RUNTIME=podman` with Podman.\
Then pick a demo to build:

- `make build-libultra-demo` for the libultra demo.
- `make build-nusys-demo` for the NuSystem demo.

If you already exported the toolchain before it included `n64rom`, run `make export-toolchain` once to add it.

On x86-64 Linux, update Gopher64 in an existing host toolchain without rebuilding it:

```bash
make update-gopher64
```

### Build in a container

This workflow works on Linux and macOS. The image contains the tools to build ROMs, not emulators.
Docker is the default. To use Podman, run Make without `sudo` and add
`CONTAINER_RUNTIME=podman` to each container command. The target names stay the same.

From the repo root, create the toolchain image first. If you switch runtimes,
build it again with the runtime you switched to. Docker and Podman keep separate images.

```bash
make docker-build-image                            # Docker
make docker-build-image CONTAINER_RUNTIME=podman   # Podman
```

Then pick a demo to build:

- `make docker-build-libultra-demo` builds `SimpleN64Demo/SimpleN64Demo.n64`.
- `make docker-build-nusys-demo` builds `SimpleN64DemoNusys/SimpleN64DemoNusys.n64`.

After editing a demo, rerun its target. Rebuild the image only if `oci/Dockerfile`
or a file it copies has changed.

To open a shell in a new container, run `make docker-shell`.

### Run a demo on Linux

The Linux host setup includes [Gopher64](https://github.com/gopher64/gopher64)
and [CEN64](https://github.com/n64dev/cen64). To start the libultra demo in Gopher64,
run these commands in Bash or Zsh.

```bash
source tools/init_n64_env.sh
make -C SimpleN64Demo run
```

Run `make -C SimpleN64Demo run2` for CEN64. For the NuSystem demo, replace `SimpleN64Demo`
with `SimpleN64DemoNusys` in either command.
The top-level build commands load the environment for their own processes.
Source the script in your terminal before calling tools or demo Makefiles directly.

### Build options

The default build includes debug symbols. Add `FINAL=YES` to a top-level demo build command
for optimization and release libraries. Add `DEBUG_SYMBOLS=YES` to keep symbols in an optimized build.

To try an existing SDK project, follow the [onetri example](tools/n64rom/README.md#try-an-sdk-makefile).
The [SDK test guide](tools/n64rom/README.md#test-sdk-compatibility) explains how to check more demos.

### Build the toolchain natively

This optional Linux setup uses your host compiler and GNU Make 4.3 or later.
The [cross-compiler script](tools/build-cross-compiler.sh) builds Binutils 2.34 and GCC 10.1 with the O32 runtime.
Its target settings follow the [original n64chain build][n64chain-build].

[n64chain-build]: https://github.com/tj90241/n64chain/blob/4271171/tools/build-posix64-toolchain.sh

On Debian, Ubuntu or Fedora, run `make deps` to install the build dependencies.
For other distributions, see the [Debian](pkg/debian_dependencies.txt) and [Fedora](pkg/fedora_dependencies.txt)
package lists. You also need Rust 1.88 or later with Cargo, plus `curl` for the boot data download.

```bash
./tools/setup_n64_toolchain.sh
make build-libultra-demo
```

If setup stops partway through, rerun the script. It reuses completed steps.
You can then [run the demo](#run-a-demo-on-linux).

## Troubleshooting

- **Incomplete installation.** Export leaves existing files alone. Resume native setup if you started it,
  or move `n64chain/` aside before trying a fresh export.
- **Missing `libopcodes-2.34.so`.** Run `source tools/init_n64_env.sh` and retry in the same terminal.
  If that fails, check that the library is present in `n64chain/`.
- **Missing `libmpc.so.3`, `libmpfr.so.6` or `libgmp.so.10`.** On Ubuntu, install the runtime packages
  `libmpc3`, `libmpfr6` and `libgmp10`, or build in a container.
- **Binutils fails at `static_assert` on GCC 15.** Rerun the current native setup script.
  It builds Binutils in GNU17 mode to avoid the [change to C23](https://gcc.gnu.org/gcc-15/porting_to.html).

## Upload a ROM to a 64drive

The upload script uses GNU `stat` and `truncate`.
Install [g64drive](https://github.com/rasky/g64drive) and connect the 64drive to the PC by USB.
Switch the N64 off, then run this from the repository root with a ROM you have already built:

```sh
tools/64drive-upload.sh --console-off SimpleN64Demo/SimpleN64Demo.n64
```

If `g64drive` is not on your `PATH`, set `G64DRIVE` to the executable's path.
The script writes to cartridge RAM and reads back the ROM to check the transfer.
It does not change saves or firmware.
After it reports a match, leave USB connected and switch the N64 on to test the ROM.

## Debugging using VS Code and GDB

The Linux VS Code tasks let you choose either demo to build or run with the host toolchain.
The included debugger configuration targets the libultra demo in CEN64.

### Prerequisites

- [Visual Studio Code](https://code.visualstudio.com/)
- [C/C++ Extension Pack](https://marketplace.visualstudio.com/items?itemName=ms-vscode.cpptools-extension-pack)
- `gdb-multiarch` (GNU Debugger with support for multiple architectures)

Open the repository folder in VS Code. From a terminal at the repository root, run the following commands.
If you last built with `FINAL=YES`, run `make -C SimpleN64Demo clean` first.

```bash
source tools/init_n64_env.sh
make -C SimpleN64Demo debug
```

This builds the demo and starts the CEN64 GDB server on port 8080.
Set a breakpoint in the source, then press **F5** in VS Code to connect and run the demo.
GDB pauses when execution reaches the breakpoint.

Normal builds include source-level debug information in the `.out` file that VS Code uses.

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
