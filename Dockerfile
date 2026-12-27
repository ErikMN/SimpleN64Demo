FROM ubuntu:noble AS builder

COPY pkg/debian_dependencies.txt /opt/

RUN apt-get update && \
  xargs -a /opt/debian_dependencies.txt apt-get install -y -f --no-install-recommends && \
  apt-get clean && rm -rf /var/lib/apt/lists/*

COPY setup_n64_toolchain.sh /opt/

RUN chmod +x /opt/setup_n64_toolchain.sh

# Execute setup_n64_toolchain.sh during image build:
RUN /opt/setup_n64_toolchain.sh

# Copy the init script here so editing it does not rebuild the toolchain:
COPY init_n64_env.sh /opt/
RUN chmod +x /opt/init_n64_env.sh

FROM scratch
COPY --from=builder /opt/n64chain /n64chain
