#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Downloads the pinned dev tools and checks every file against the SHA-256 recorded in
# container/sha256sums. Those hashes live in this repository, so a release asset that is
# replaced on the download server (together with its .sha256 file) is rejected.
#
#   container/fetch-tools.sh urls TOOL=VERSION...           print the download URLs
#   container/fetch-tools.sh fetch DIR TOOL=VERSION...      download and verify into DIR
#   container/fetch-tools.sh install BINDIR TOOL=VERSION... fetch, unpack, install the binary
#
# Tools: rust (host toolchain + Windows std, `fetch` only), cargo-deny, cargo-about,
# cargo-cyclonedx, ruff. Versions come from scripts/versions.sh; after a version bump,
# add the new hashes to container/sha256sums (scripts/versions.sh --check names them).
set -eu
sums="$(cd "$(dirname "$0")" && pwd)/sha256sums"

urls() { # TOOL VERSION
  gh=https://github.com
  case "$1" in
    rust)
      echo "https://static.rust-lang.org/dist/rust-$2-x86_64-unknown-linux-gnu.tar.xz"
      echo "https://static.rust-lang.org/dist/rust-std-$2-x86_64-pc-windows-gnu.tar.xz" ;;
    cargo-deny) echo "$gh/EmbarkStudios/cargo-deny/releases/download/$2/cargo-deny-$2-x86_64-unknown-linux-musl.tar.gz" ;;
    cargo-about) echo "$gh/EmbarkStudios/cargo-about/releases/download/$2/cargo-about-$2-x86_64-unknown-linux-musl.tar.gz" ;;
    cargo-cyclonedx) echo "$gh/CycloneDX/cyclonedx-rust-cargo/releases/download/cargo-cyclonedx-$2/cargo-cyclonedx-x86_64-unknown-linux-gnu.tar.xz" ;;
    ruff) echo "$gh/astral-sh/ruff/releases/download/$2/ruff-x86_64-unknown-linux-musl.tar.gz" ;;
    *) echo "fetch-tools: unknown tool: $1" >&2; return 64 ;;
  esac
}

fetch_one() { # URL DIR
  expected="$(awk -v u="$1" '$1 !~ /^#/ && $2 == u { print $1 }' "$sums")"
  if [ -z "$expected" ]; then
    echo "fetch-tools: no SHA-256 in container/sha256sums for $1" >&2
    return 1
  fi
  file="$2/${1##*/}"
  curl -fsSL --proto '=https' --tlsv1.2 --retry 3 -o "$file" "$1"
  actual="$(sha256sum "$file" | cut -d' ' -f1)"
  if [ "$actual" != "$expected" ]; then
    echo "fetch-tools: SHA-256 mismatch for $1: got $actual, expected $expected" >&2
    rm -f "$file"
    return 1
  fi
  echo "fetch-tools: verified ${1##*/}" >&2
}

cmd="${1:-}"
[ $# -gt 0 ] && shift
case "$cmd" in
  urls) ;;
  fetch | install) dir="${1:?missing directory}"; shift; mkdir -p "$dir" ;;
  *) echo "usage: $0 urls|fetch DIR|install BINDIR TOOL=VERSION..." >&2; exit 64 ;;
esac

for pair in "$@"; do
  tool="${pair%%=*}"; version="${pair#*=}"
  case "$pair" in *=?*) ;; *) echo "fetch-tools: expected TOOL=VERSION, got: $pair" >&2; exit 64 ;; esac
  list="$(urls "$tool" "$version")"
  case "$cmd" in
    urls) echo "$list" ;;
    fetch) for u in $list; do fetch_one "$u" "$dir"; done ;;
    install)
      [ "$tool" != rust ] || { echo "fetch-tools: rust is fetch-only" >&2; exit 64; }
      work="$(mktemp -d)"
      fetch_one "$list" "$work"
      tar -C "$work" -xf "$work/${list##*/}"
      found="$(find "$work" -type f -name "$tool" | head -n1)"
      [ -n "$found" ] || { echo "fetch-tools: $tool not found in ${list##*/}" >&2; exit 1; }
      install -m 0755 "$found" "$dir/$tool"
      rm -rf "$work" ;;
  esac
done
