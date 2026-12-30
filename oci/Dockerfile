# Use the repository root as the build context so COPY can reach pkg/ and tools/.

# Build n64rom separately so Rust is not needed in the demo build image.
FROM docker.io/library/rust:1.88-bookworm AS n64rom
WORKDIR /build
COPY tools/n64rom/Cargo.toml tools/n64rom/Cargo.lock tools/n64rom/install.sh ./
COPY tools/n64rom/src ./src
RUN ./install.sh /out

# Export just n64rom and its boot data to update an existing host toolchain.
FROM scratch AS n64rom-export
COPY --from=n64rom /out/ /n64chain/tools/bin/

# Share the compiler and SDK between the container image and Linux host export.
FROM docker.io/library/ubuntu:noble AS toolchain

COPY pkg/debian_dependencies.txt /opt/

RUN apt-get update && \
  xargs -a /opt/debian_dependencies.txt apt-get install -y -f --no-install-recommends && \
  apt-get clean && rm -rf /var/lib/apt/lists/*

COPY tools/setup_n64_toolchain.sh tools/build-cross-compiler.sh tools/check-toolchain.sh /opt/tools/

RUN chmod +x /opt/tools/setup_n64_toolchain.sh

# Set up the cross-compiler and SDK. The Rust stage supplies n64rom.
RUN /opt/tools/setup_n64_toolchain.sh --without-n64rom --without-cen64 --without-gopher64

# Build-only container image.
FROM toolchain AS builder

# Copy the init script here so editing it does not rebuild the toolchain:
COPY tools/init_n64_env.sh /opt/tools/
RUN chmod +x /opt/tools/init_n64_env.sh

# Copy n64rom last so changes to it do not rebuild the cross-compiler.
COPY --from=n64rom /out/ /opt/n64chain/tools/bin/

# Install emulators only when exporting the Linux host toolchain.
FROM toolchain AS host-toolchain
COPY tools/install-cen64.sh /opt/tools/
RUN /opt/tools/install-cen64.sh /opt/n64chain

COPY tools/install-gopher64.sh /opt/tools/
RUN /opt/tools/install-gopher64.sh /opt/n64chain/tools/bin

# Copy n64rom last so changes to it do not rebuild the emulators.
COPY --from=n64rom /out/ /opt/n64chain/tools/bin/

FROM scratch
COPY --from=host-toolchain /opt/n64chain /n64chain
