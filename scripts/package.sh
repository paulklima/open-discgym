#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Packs one release archive; used by scripts/release-local.sh and .github/workflows/release.yml.
#
#   scripts/package.sh TARGET VERSION OUTDIR BINARY
#     -> OUTDIR/discgym-VERSION-TARGET.zip     (Windows targets)
#     -> OUTDIR/discgym-VERSION-TARGET.tar.gz  (everything else)
#
# Reproducible: files sorted, owner 0/0 without names, permissions normalised, every
# timestamp set to SOURCE_DATE_EPOCH (default: time of the last commit).
# PYTHON names the Python interpreter for zip files (default python3).
set -eu
cd "$(dirname "$0")/.."

[ $# -eq 4 ] || { echo "usage: $0 TARGET VERSION OUTDIR BINARY" >&2; exit 64; }
target="$1"; version="$2"; outdir="$3"; binary="$4"
python="${PYTHON:-python3}"
# zip stores local time: UTC keeps the archive the same on every machine.
TZ=UTC
export TZ

epoch="${SOURCE_DATE_EPOCH:-}"
[ -n "$epoch" ] || epoch="$(git log -1 --format=%ct 2>/dev/null || true)"
if [ -z "$epoch" ]; then
  echo "package: no SOURCE_DATE_EPOCH and no git history, using the current time" >&2
  epoch="$(date +%s)"
fi
# zip cannot store times before 1980.
[ "$epoch" -ge 315532800 ] || epoch=315532800

name="discgym-${version}-${target}"
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
mkdir "$stage/$name"
cp "$binary" README.md LICENSE-MIT LICENSE-APACHE CHANGELOG.md "$stage/$name/"
chmod 644 "$stage/$name"/*
chmod 755 "$stage/$name" "$stage/$name/$(basename "$binary")"
find "$stage/$name" -exec touch -h -d "@$epoch" {} +

mkdir -p "$outdir"
case "$target" in
  *windows*)
    (cd "$stage" && "$python" -m zipfile -c "$name.zip" "$name")
    mv "$stage/$name.zip" "$outdir/" ;;
  *)
    tar -C "$stage" --sort=name --owner=0 --group=0 --numeric-owner --mtime="@$epoch" \
      --format=gnu -cf "$stage/$name.tar" "$name"
    gzip -n -9 "$stage/$name.tar"
    mv "$stage/$name.tar.gz" "$outdir/" ;;
esac
echo "package: $outdir/$name.$(case "$target" in *windows*) echo zip;; *) echo tar.gz;; esac)"
