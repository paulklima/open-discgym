#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Local dry run of the release workflow (.github/workflows/release.yml), without GitHub.
# Usage: scripts/release-local.sh [VERSION]
#   default VERSION: "vX.Y.Z-local" from Cargo.toml; release checks (tag = version,
#   CHANGELOG section) are then warnings. An explicit "vX.Y.Z" makes them errors.
#
# Uses the same scripts as the release workflow (package.sh, metadata.sh, verify-dist.sh)
# and produces in dist/<version>/:
#   discgym-<version>-x86_64-unknown-linux-gnu.tar.gz (+ .cdx.json SBOM)
#   discgym-<version>-x86_64-pc-windows-gnu.zip        (+ .cdx.json SBOM)
#   THIRD_PARTY_LICENSES.txt, SHA256SUMS
# Differences to the real release: Windows is the gnu cross build (mingw) instead of msvc
# with static CRT, and the Linux build runs here instead of on ubuntu-latest. The dry run
# of the workflow itself on GitHub: see CONTRIBUTING.md, "Releases".
# dist/<version> is only replaced when everything succeeded.
set -eu
cd "$(dirname "$0")/.."

pkg_version="$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)"
version="${1:-v${pkg_version}-local}"
case "$version" in
  "" | .* | *[!A-Za-z0-9._-]*) echo "release-local: invalid version '$version' (letters, digits, . _ -)" >&2; exit 64 ;;
esac
final="dist/${version}"
linux=x86_64-unknown-linux-gnu
windows=x86_64-pc-windows-gnu

step() { printf '\n== %s\n' "$*"; }
have() { command -v "$1" >/dev/null 2>&1; }

# Preflight: a release dry run must not skip anything, so every tool is required.
missing=""
for tool in cargo rustc python3 ruff cargo-deny cargo-about cargo-cyclonedx sha256sum objdump gzip; do
  have "$tool" || missing="$missing $tool"
done
python3 -c "import pytest" 2>/dev/null || missing="$missing pytest"
win_sysroot="$(rustc --print sysroot 2>/dev/null)/lib/rustlib/$windows"
[ -d "$win_sysroot" ] || missing="$missing rust-target:$windows"
have x86_64-w64-mingw32-gcc || missing="$missing x86_64-w64-mingw32-gcc"
if [ -n "$missing" ]; then
  echo "release-local: missing tools:$missing" >&2
  echo "Run it in the build container: make CONTAINER=1 dist (needs podman or docker)." >&2
  echo "Nothing was changed in $final." >&2
  exit 1
fi
host="$(rustc -vV | sed -n 's/^host: //p')"
[ "$host" = "$linux" ] || { echo "release-local: needs a $linux host, this is $host" >&2; exit 1; }

step "release preflight"
strict=0
if [ "$version" = "v$pkg_version" ]; then
  strict=1
else
  case "$version" in
    v[0-9]*-*) ;;
    v[0-9]*) echo "release-local: $version does not match Cargo.toml (v$pkg_version)" >&2; exit 1 ;;
  esac
fi
if ! scripts/release-preflight.sh "v$pkg_version"; then
  [ "$strict" = 0 ] || { echo "release-local: not releasable as $version" >&2; exit 1; }
  echo "warning: a real release of v$pkg_version would stop here (see above)"
fi

# Build into a staging folder; replace $final only when everything succeeded.
mkdir -p dist
out="$(mktemp -d "dist/.${version}.XXXXXX")"
log="$out.check.log"
trap 'rm -rf "$out" "$log"' EXIT

step "checks (scripts/check.sh)"
if ! DISCGYM_CHECK_STRICT=1 scripts/check.sh >"$log" 2>&1; then
  tail -n 60 "$log" >&2
  mv "$log" dist/release-local-checks.log
  echo "release-local: checks failed (last 60 lines above, all in dist/release-local-checks.log)." >&2
  echo "Nothing was changed in $final." >&2
  exit 1
fi
echo "all checks passed"

# Linux: host build (target/release/discgym, the same binary `make release` builds).
step "build $linux"
cargo build --locked --release -p discgym
scripts/package.sh "$linux" "$version" "$out" target/release/discgym

step "build $windows"
cargo build --locked --release --target "$windows" -p discgym
scripts/package.sh "$windows" "$version" "$out" "target/$windows/release/discgym.exe"

step "third-party licences and SBOMs"
scripts/metadata.sh "$version" "$out" "$linux" "$windows"

step "checksums"
(cd "$out" && sha256sum -- * > SHA256SUMS)

step "verify artefacts"
scripts/verify-dist.sh "$out" "$version"

chmod 755 "$out"
rm -rf "$final"
mv "$out" "$final"
rm -f "$log"
trap - EXIT

step "done"
ls -l "$final"
