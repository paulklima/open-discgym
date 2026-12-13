# Casket.Containerfile — Extension recipe for the casket sandbox image
#
# This Containerfile extends the casket base image with extra tools and
# dependencies. casket detects it automatically and builds the resulting
# image on launch.
#
# Two locations are supported. When both are present, the project layer
# stacks on top of the user layer (base → user → project):
#
#   1. User layer — <state_dir>/image/Casket.Containerfile
#      Per-user extensions, shared across every project on this machine.
#      Seeded by the first launch. Opt-in via global config:
#          [image]
#          user_sandbox_image_recipe = true
#
#   2. Project layer — .casket/Casket.Containerfile in your project
#      Per-project extensions. Seeded by `casket init` and enabled by
#      default. Toggle via [image] sandbox_image_recipe in config.
#
# Use `casket --rebuild` to force a rebuild at either layer. Editing this
# file alone does not trigger an automatic rebuild yet — pass --rebuild
# after edits.
#
# Note: For large build contexts, add a .dockerignore alongside this
# file to keep the upload small.

# `casket:base` is the name a recipe writes, not a local image: casket
# resolves it onto this state directory's own base when it builds.
FROM casket:base

# --- mft-challenge-disc ---------------------------------------------------
# Python 3 tools (stdlib only) and their tests, git-flow, USB capture
# analysis (tshark). The sandbox sees no USB devices: everything that talks
# to the board runs on the host (see tools/sensor/).
USER root
RUN apt-get update \
    && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        python3-pip python3-venv python3-pytest \
        python3-numpy python3-scipy python3-matplotlib \
        tshark \
        git-flow \
    && rm -rf /var/lib/apt/lists/*
USER nhp

# Rust (docs/architecture.md): the toolchain itself is the
# project feature .casket/features/rust/ (enabled in .casket/config.toml).
# Here only what cannot be relocated under a feature prefix: the Windows
# cross linker (mingw-w64) and the Linux dev headers hidapi (libudev) and
# Bevy (ALSA, Wayland/X11, Vulkan) link against.
USER root
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        pkg-config libudev-dev libusb-1.0-0-dev \
        libasound2-dev libwayland-dev libxkbcommon-dev libx11-dev libxcursor-dev \
        libxi-dev libxrandr-dev mesa-vulkan-drivers \
        mingw-w64 \
    && rm -rf /var/lib/apt/lists/*
USER nhp

# --- Examples (commented out) ---

# Install system packages:
# USER root
# RUN apt-get update && apt-get install -y --no-install-recommends \
#         postgresql-client \
#     && rm -rf /var/lib/apt/lists/*
# USER nhp

# Python + pip:
# USER root
# RUN apt-get update && apt-get install -y --no-install-recommends \
#         python3 python3-pip python3-venv \
#     && rm -rf /var/lib/apt/lists/*
# USER nhp

# Node.js packages (global):
# RUN npm install -g typescript ts-node

# Rust toolchain (installed as user nhp):
# RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
# ENV PATH="/home/nhp/.cargo/bin:${PATH}"

# The docker client, buildx and compose already arrive as the `docker-cli`
# image feature on every backend; which engine they reach is `[containers] mode`.
