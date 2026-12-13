#!/bin/sh
# Runs a command in the build container (container/Containerfile), so the host needs only
# podman or docker. Usage: scripts/in-container.sh <command> [args...]
#   e.g. scripts/in-container.sh cargo build --release
#
# - The image is built on first use and rebuilt when the Containerfile or a pinned
#   version changes (tag = hash of both).
# - The project is mounted at the same path as on the host, so target/ and dist/ land in
#   the project folder and belong to the calling user.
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
    rm -rf "$cache" 2>/dev/null || { [ "$engine" = podman ] && podman unshare rm -rf "$cache"; }
  fi
  exit 0
fi

if [ -z "$engine" ]; then
  echo "in-container: neither podman nor docker is installed." >&2
  echo "Install one of them, or run natively with all tools installed: make CONTAINER=0 ..." >&2
  exit 1
fi

# Versions: Rust from rust-toolchain.toml, tools from the pins in .casket/config.toml.
pin() { sed -n "/^\[features\.pin\.$1\]/{n;s/^version = \"\(.*\)\"/\1/p;}" .casket/config.toml; }
rust="$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)"
args="RUST_VERSION=$rust CARGO_DENY_VERSION=$(pin cargo-deny) CARGO_ABOUT_VERSION=$(pin cargo-about)"
args="$args CARGO_CYCLONEDX_VERSION=$(pin cargo-cyclonedx) RUFF_VERSION=$(pin ruff)"
for a in $args; do
  case "$a" in *=) echo "in-container: version missing for ${a%=}" >&2; exit 1;; esac
done

hash="$( { cat container/Containerfile; echo "$args"; } | sha256sum | cut -c1-12)"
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
[ -t 0 ] && [ -t 1 ] && tty_opts="-it"

# shellcheck disable=SC2086 # option lists
exec "$engine" run --rm $tty_opts $user_opts \
  --security-opt label=disable \
  -v "$root:$root" -w "$root" \
  -v "$cache:/cargo" \
  -e HOME=/tmp -e CARGO_TERM_COLOR="${CARGO_TERM_COLOR:-auto}" \
  "$image" "$@"
