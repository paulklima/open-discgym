#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Third-party licences and one CycloneDX SBOM per release target; used by
# scripts/release-local.sh and .github/workflows/release.yml.
#
#   scripts/metadata.sh VERSION OUTDIR TARGET...
#     -> OUTDIR/THIRD_PARTY_LICENSES.txt              (all targets)
#     -> OUTDIR/discgym-VERSION-TARGET.cdx.json       (the dependencies of that build)
#
# The SBOM describes the discgym binary for TARGET (--target), so Windows-only crates such
# as hidapi are in the Windows SBOM. Absolute paths of the build folder are replaced by
# "." so no host path or user name is published.
set -eu
cd "$(dirname "$0")/.."

[ $# -ge 3 ] || { echo "usage: $0 VERSION OUTDIR TARGET..." >&2; exit 64; }
version="$1"; outdir="$2"; shift 2
root="$(pwd)"
mkdir -p "$outdir"

# SBOM timestamps follow SOURCE_DATE_EPOCH (default: time of the last commit).
if [ -z "${SOURCE_DATE_EPOCH:-}" ]; then
  SOURCE_DATE_EPOCH="$(git log -1 --format=%ct 2>/dev/null || date +%s)"
fi
export SOURCE_DATE_EPOCH

cargo about generate --locked about.hbs -o "$outdir/THIRD_PARTY_LICENSES.txt"

for target in "$@"; do
  find crates -name '*.cdx.json' -exec rm -f {} +
  cargo cyclonedx --format json --spec-version 1.6 --describe binaries --target "$target"
  sbom="crates/discgym/discgym_bin.cdx.json"
  [ -f "$sbom" ] || { echo "metadata: cargo cyclonedx wrote no $sbom" >&2; exit 1; }
  python3 - "$sbom" "$outdir/discgym-${version}-${target}.cdx.json" "$root" <<'PY'
import json
import sys

src, dst, root = sys.argv[1:4]


def clean(v):
    if isinstance(v, dict):
        return {k: clean(x) for k, x in v.items()}
    if isinstance(v, list):
        return [clean(x) for x in v]
    if isinstance(v, str):
        return v.replace("file://" + root, "file://.").replace(root, ".")
    return v


with open(src) as f:
    bom = clean(json.load(f))
with open(dst, "w") as f:
    json.dump(bom, f, indent=2)
    f.write("\n")
PY
  rm -f "$sbom"
done
ls -l "$outdir"
