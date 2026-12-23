FROM ubuntu:24.04

LABEL org.opencontainers.image.source="https://github.com/wpanas/gt3-cup-racer"
LABEL org.opencontainers.image.description="CI build and headless visual-regression image for GT3 Cup Racer"

ENV DEBIAN_FRONTEND=noninteractive

RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential \
    ca-certificates \
    clang \
    curl \
    ffmpeg \
    git \
    libasound2-dev \
    libudev-dev \
    libwayland-dev \
    libx11-dev \
    libxkbcommon-dev \
    libvulkan1 \
    mesa-vulkan-drivers \
    mold \
    pkg-config \
    python3 \
    && rm -rf /var/lib/apt/lists/*

ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:$PATH

RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
    | sh -s -- -y --no-modify-path --default-toolchain none --profile minimal

COPY rust-toolchain.toml /tmp/toolchain/rust-toolchain.toml

RUN CHANNEL="$(python3 -c 'import tomllib; print(tomllib.load(open("/tmp/toolchain/rust-toolchain.toml", "rb"))["toolchain"]["channel"])')" \
    && rustup toolchain install "$CHANNEL" --profile minimal \
        --component clippy,rustfmt,llvm-tools-preview \
        --target wasm32-unknown-unknown \
    && rustup default "$CHANNEL" \
    && cargo install --locked cargo-llvm-cov \
    && rm -rf /tmp/toolchain /usr/local/cargo/registry/cache \
    && chmod -R a+rX /usr/local/rustup /usr/local/cargo

ENV CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=clang \
    WGPU_BACKEND=vulkan
