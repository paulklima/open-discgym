#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Single source of truth for tool versions and release limits.
#
#   scripts/versions.sh [NAME...]   print NAME=VERSION lines (all names if none given)
#   scripts/versions.sh --check     fail if a copy disagrees with the source
#
# Sources:
#   rust, cargo-deny, cargo-about, cargo-cyclonedx, ruff: [features.pin.<name>] in
#     .casket/config.toml (casket reads them there). rust-toolchain.toml must agree.
#   glibc: the highest GLIBC_x.y symbol version the Linux release binary may need
#     (checked by scripts/verify-dist.sh; README.md and CONTRIBUTING.md state it).
# Every download of a pinned tool is checked against container/sha256sums.
set -eu
cd "$(dirname "$0")/.."

TOOLS="rust cargo-deny cargo-about cargo-cyclonedx ruff"
GLIBC_MAX="2.35"

pin() { sed -n "/^\[features\.pin\.$1\]/{n;s/^version = \"\(.*\)\"/\1/p;}" .casket/config.toml; }

value() {
  case "$1" in
    glibc) echo "$GLIBC_MAX" ;;
    rust | cargo-deny | cargo-about | cargo-cyclonedx | ruff) pin "$1" ;;
    *) echo "versions: unknown name: $1" >&2; exit 64 ;;
  esac
}

if [ "${1:-}" != "--check" ]; then
  [ $# -gt 0 ] || set -- $TOOLS glibc
  for name in "$@"; do
    v="$(value "$name")"
    [ -n "$v" ] || { echo "versions: no version for $name in .casket/config.toml" >&2; exit 1; }
    echo "$name=$v"
  done
  exit 0
fi

fail=0
bad() { echo "versions: $*" >&2; fail=1; }

for name in $TOOLS; do
  [ -n "$(pin "$name")" ] || bad "no [features.pin.$name] version in .casket/config.toml"
done

channel="$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)"
[ "$channel" = "$(pin rust)" ] ||
  bad "rust-toolchain.toml channel ($channel) != [features.pin.rust] ($(pin rust)) in .casket/config.toml"

# Every pinned download needs a SHA-256 in container/sha256sums.
# shellcheck disable=SC2046 # one word per tool
for url in $(container/fetch-tools.sh urls $(scripts/versions.sh rust cargo-deny cargo-about cargo-cyclonedx ruff)); do
  awk -v u="$url" '$1 !~ /^#/ && $2 == u { found = 1 } END { exit !found }' container/sha256sums ||
    bad "no SHA-256 in container/sha256sums for $url"
done

# No hard-coded copies: workflows, scripts, Makefile and the Containerfile read the versions.
for name in cargo-deny cargo-about cargo-cyclonedx ruff; do
  v="$(pin "$name")"
  [ -n "$v" ] || continue
  hits="$(grep -rnF -e "$name@" -e "version: \"$v\"" .github Makefile scripts container/Containerfile 2>/dev/null |
    grep -v '^scripts/versions\.sh:' || true)"
  [ -z "$hits" ] || bad "hard-coded $name version (read it from scripts/versions.sh): $hits"
done
hits="$(grep -rnE 'toolchain: *"?[0-9]' .github 2>/dev/null || true)"
[ -z "$hits" ] || bad "hard-coded Rust toolchain in a workflow (rust-toolchain.toml is the source): $hits"

# The documented glibc requirement matches the checked one.
for doc in README.md CONTRIBUTING.md; do
  grep -qF "glibc ≥ $GLIBC_MAX" "$doc" || bad "$doc must state \"glibc ≥ $GLIBC_MAX\" (GLIBC_MAX in scripts/versions.sh)"
done

[ "$fail" = 0 ] || exit 1
echo "versions: all copies agree ($(scripts/versions.sh | tr '\n' ' '))"
