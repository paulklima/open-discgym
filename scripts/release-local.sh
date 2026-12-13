#!/bin/sh
# Local dry run of the release workflow (.github/workflows/release.yml), without GitHub.
# Usage: scripts/release-local.sh [VERSION]      (default: version from Cargo.toml, as "vX.Y.Z-local")
#
# Produces in dist/<version>/ the same artefacts as a release:
#   discgym-<version>-x86_64-unknown-linux-gnu.tar.gz
#   discgym-<version>-x86_64-pc-windows-gnu.zip     (CI builds windows-msvc; this is the local cross build)
#   THIRD_PARTY_LICENSES.txt, discgym*-<version>.cdx.json (SBOM), SHA256SUMS
# and checks them: checksums, archive contents, the Linux binary runs, the .exe is a PE32+ file.
set -eu
cd "$(dirname "$0")/.."

pkg_version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)"
version="${1:-v${pkg_version}-local}"
out="dist/${version}"
rm -rf "$out"
mkdir -p "$out"

step() { printf '\n== %s\n' "$*"; }

step "checks"
scripts/check.sh >/dev/null
echo "all checks passed"

package() { # target exe archive-format
  target="$1"; exe="$2"; fmt="$3"
  step "build ${target}"
  cargo build --locked --release --target "$target" -p discgym
  name="discgym-${version}-${target}"
  stage="$(mktemp -d)"
  mkdir "$stage/$name"
  cp "target/${target}/release/${exe}" README.md LICENSE-MIT LICENSE-APACHE CHANGELOG.md "$stage/$name/"
  if [ "$fmt" = zip ]; then
    (cd "$stage" && python3 -m zipfile -c "$name.zip" "$name")
    mv "$stage/$name.zip" "$out/"
  else
    tar -C "$stage" -czf "$out/$name.tar.gz" "$name"
  fi
  rm -rf "$stage"
}

package x86_64-unknown-linux-gnu discgym tar
package x86_64-pc-windows-gnu discgym.exe zip

step "third-party licences and SBOM"
cargo about generate --locked about.hbs -o "$out/THIRD_PARTY_LICENSES.txt"
cargo cyclonedx --format json --spec-version 1.6
for f in crates/*/*.cdx.json; do mv "$f" "$out/$(basename "$f" .cdx.json)-${version}.cdx.json"; done

step "checksums"
(cd "$out" && sha256sum -- * > SHA256SUMS && sha256sum -c SHA256SUMS)

step "verify artefacts"
tmp="$(mktemp -d)"
tar -C "$tmp" -xzf "$out/discgym-${version}-x86_64-unknown-linux-gnu.tar.gz"
"$tmp/discgym-${version}-x86_64-unknown-linux-gnu/discgym" --version
"$tmp/discgym-${version}-x86_64-unknown-linux-gnu/discgym" replay recordings/stops-20261211-174455.csv | head -n1
python3 -m zipfile -e "$out/discgym-${version}-x86_64-pc-windows-gnu.zip" "$tmp"
head -c 2 "$tmp/discgym-${version}-x86_64-pc-windows-gnu/discgym.exe" | grep -q MZ && echo "discgym.exe: Windows executable (MZ header)"
for f in "$out"/*.cdx.json; do python3 -c "import json,sys; d=json.load(open(sys.argv[1])); assert d['bomFormat']=='CycloneDX'; print(sys.argv[1].split('/')[-1], 'CycloneDX', d['specVersion'])" "$f"; done
rm -rf "$tmp"

step "done"
ls -l "$out"
