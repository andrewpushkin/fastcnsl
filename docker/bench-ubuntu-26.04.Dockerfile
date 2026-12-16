# Terminal benchmark image: fastcnsl against Konsole, xterm and the
# Ubuntu terminals (Ptyxis, the default since 25.10, and GNOME Terminal)
# on Ubuntu 26.04. Used by `make bench`; see scripts/bench/run.sh.
#
# Same build dependencies as linux-x86_64.Dockerfile, with Rust from
# rustup instead of the rust: image. fastcnsl is compiled inside the
# container from the mounted source tree (target/bench-ubuntu-26.04), so
# it is linked against this image's glibc and Mesa.
#
# Two display modes (BENCH_DISPLAY):
#   xvfb  virtual X server, software rendering (llvmpipe / lavapipe)
#   host  the host's X server (WSLg :0) with /dev/dxg passed in, so
#         Mesa's d3d12 driver renders on the Windows GPU

FROM ubuntu:26.04

ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
        # build: a C compiler and GPUI's headers (Rust from rustup below)
        ca-certificates curl gcc libc6-dev pkg-config \
        libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libwayland-dev libx11-dev \
        # fastcnsl at run time: X11 keyboard, Vulkan / GL (Mesa)
        libxkbcommon-x11-0 libx11-xcb1 libxcursor1 libxrandr2 libxi6 \
        libvulkan1 mesa-vulkan-drivers libegl1 libgl1 libgl1-mesa-dri \
        # the terminals compared
        konsole xterm gnome-terminal ptyxis \
        # display, session bus, fonts
        xvfb x11-utils xdotool dbus dbus-x11 at-spi2-core \
        fontconfig fonts-dejavu-core \
        # the harness
        python3 python3-xlib procps coreutils \
    && rm -rf /var/lib/apt/lists/*

# Rust: rust-version in Cargo.toml.
ARG RUST_VERSION=1.100.0
ENV RUSTUP_HOME=/usr/local/rustup PATH=/usr/local/cargo/bin:$PATH
RUN curl -fsSL https://sh.rustup.rs | CARGO_HOME=/usr/local/cargo sh -s -- -y --no-modify-path \
        --profile minimal --default-toolchain "$RUST_VERSION" \
    && chmod -R a+w "$RUSTUP_HOME"

# CARGO_HOME lives in the shared crate cache (see Makefile); it must be
# writable by the non-root user the container runs as.
ENV CARGO_HOME=/cargo
RUN mkdir -p /cargo && chmod 1777 /cargo

WORKDIR /work
