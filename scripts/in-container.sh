#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Runs a command in the build container (container/Containerfile), so the host needs only
# podman or docker. Usage: scripts/in-container.sh <command> [args...]
#   e.g. scripts/in-container.sh cargo build --release
#
# - The image is built on first use and rebuilt when a file in container/ or a pinned
#   version changes (tag = hash of both).
# - The project is mounted at /src, so target/ and dist/ land in the project folder and
#   belong to the calling user, and no host path (user name) ends up in build output.
# - .git is mounted read-only. The container isolates the toolchain; it is NOT a security
#   boundary: build scripts and proc macros of all dependencies run inside with network
#   access and can write the project folder. The read-only .git keeps them from planting
#   git hooks or config that would run on the host.
# - Cargo downloads are cached in ${XDG_CACHE_HOME:-~/.cache}/open-discgym/cargo.
# - ENGINE=podman|docker picks the engine (default: podman if installed, else docker).
set -eu
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

repo="localhost/open-discgym-build"
cache="${XDG_CACHE_HOME:-$HOME/.cache}/open-discgym/cargo"

engine="${ENGINE:-}"
if [ -z "$engine" ]; then
  if command -v podman >/dev/null 2>&1; then engine=podman
  elif command -v docker >/dev/null 2>&1; then engine=docker
  fi
fi

if [ "${1:-}" = "--clean" ]; then
  if [ -n "$engine" ]; then
    images="$("$engine" images --format '{{.Repository}}:{{.Tag}}' | grep "^$repo:" || true)"
    if [ -n "$images" ]; then
      echo "in-container: removing $(echo "$images" | tr '\n' ' ')" >&2
      # shellcheck disable=SC2086 # list of image names
      "$engine" rmi -f $images >/dev/null
    else
      echo "in-container: no build images" >&2
    fi
  else
    echo "in-container: no podman/docker, no images to remove" >&2
  fi
  if [ -d "$cache" ]; then
    echo "in-container: removing the cargo cache $cache" >&2
    # Rootless containers can leave files the host user may only delete via the engine.
    if ! rm -rf "$cache" 2>/dev/null; then
      [ "$engine" = podman ] || { echo "in-container: could not remove $cache" >&2; exit 1; }
      podman unshare rm -rf "$cache"
    fi
  fi
  exit 0
fi

if [ -z "$engine" ]; then
  echo "in-container: neither podman nor docker is installed." >&2
  echo "Install one of them, or run natively with all tools installed: make CONTAINER=0 ..." >&2
  exit 1
fi

# Versions: scripts/versions.sh (single source), as build args RUST_VERSION=... etc.
pairs="$(scripts/versions.sh rust cargo-deny cargo-about cargo-cyclonedx ruff)"
args=""
for pair in $pairs; do
  name="$(echo "${pair%%=*}" | tr 'a-z-' 'A-Z_')_VERSION"
  args="$args $name=${pair#*=}"
done

# The tag covers everything in the build context (Containerfile, fetch script, hashes).
hash="$( { cat container/*; echo "$args"; } | sha256sum | cut -c1-12)"
image="$repo:$hash"

if ! "$engine" image inspect "$image" >/dev/null 2>&1; then
  echo "in-container: building $image (first time only, takes a few minutes)" >&2
  build_args=""
  for a in $args; do build_args="$build_args --build-arg $a"; done
  # shellcheck disable=SC2086 # build_args is a list of words
  "$engine" build -t "$image" $build_args -f container/Containerfile container >&2
fi

mkdir -p "$cache"

# Make files created in the container belong to the calling user.
# Rootless podman/docker: container root is the calling user. Rootful docker: run as uid.
user_opts=""
if [ "$engine" = podman ]; then
  [ "$(id -u)" = 0 ] || user_opts="--userns=keep-id"
elif ! "$engine" info 2>/dev/null | grep -q rootless; then
  user_opts="--user $(id -u):$(id -g)"
fi

tty_opts=""
if [ -t 0 ] && [ -t 1 ]; then tty_opts="-it"; fi

# Reproducible archive timestamps (scripts/package.sh): the last commit's time, read here
# because the container's git may not see a worktree's main .git.
epoch="${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct 2>/dev/null || true)}"

# Image and command; .git (a folder, or a file in a git worktree) read-only in front.
if [ -e "$root/.git" ]; then set -- -v "$root/.git:/src/.git:ro" "$image" "$@"; else set -- "$image" "$@"; fi

# label=disable: SELinux would otherwise block the bind mounts; relabelling them with :z
# would change the labels of the host files instead.
# shellcheck disable=SC2086 # option lists
exec "$engine" run --rm $tty_opts $user_opts \
  --security-opt label=disable \
  -v "$root:/src" -w /src \
  -v "$cache:/cargo" \
  -e HOME=/tmp -e CARGO_TERM_COLOR="${CARGO_TERM_COLOR:-auto}" -e SOURCE_DATE_EPOCH="$epoch" \
  "$@"
