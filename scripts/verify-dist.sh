#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Verifies a folder of release artefacts; used by scripts/release-local.sh and by
# .github/workflows/release.yml before the draft release is created.
#
#   scripts/verify-dist.sh DIR VERSION     (DIR relative to the project folder)
#
# Exits non-zero on the first problem. Checks:
#   - SHA256SUMS lists every file and matches;
#   - one Linux .tar.gz and one Windows .zip with binary, README, licences, CHANGELOG;
#   - Linux binary: `--version` prints the Cargo version, a replay runs, the highest
#     required GLIBC_x.y version is <= glibc in scripts/versions.sh, archive owner is 0/0;
#   - Windows .exe: PE32+ (MZ header, pei-x86-64), imports no C/C++ runtime DLL that a
#     user would have to install (msvc: static CRT, no vcruntime/UCRT imports);
#   - one CycloneDX 1.6 SBOM per archive, for that target, describing discgym;
#   - no absolute path of the build folder or home folder in any text artefact.
set -eu
cd "$(dirname "$0")/.."

[ $# -eq 2 ] || { echo "usage: $0 DIR VERSION" >&2; exit 64; }
dir="$1"; version="$2"
root="$(pwd)"
python="${PYTHON:-python3}"
pkg_version="$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)"
glibc_max="$(scripts/versions.sh glibc)"; glibc_max="${glibc_max#glibc=}"
recording="recordings/stops-20261211-174455.csv"

fail() { echo "verify-dist: $*" >&2; exit 1; }
ok() { echo "  ok: $*"; }

[ -d "$dir" ] || fail "no folder $dir"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

echo "== verify $dir ($version)"

# Checksums: every file listed, every listed file matches.
[ -f "$dir/SHA256SUMS" ] || fail "SHA256SUMS missing"
for f in "$dir"/*; do
  b="${f##*/}"
  [ "$b" = SHA256SUMS ] && continue
  awk -v b="$b" '$2 == b { f = 1 } END { exit !f }' "$dir/SHA256SUMS" || fail "$b is not in SHA256SUMS"
done
(cd "$dir" && sha256sum --quiet -c SHA256SUMS) || fail "SHA256SUMS does not match"
ok "SHA256SUMS"

expect_files() { # folder files...
  d="$1"; shift
  for f in "$@"; do [ -f "$d/$f" ] || fail "${d##*/}: $f missing"; done
}

# Exactly one archive per platform.
linux=""; windows=""
for f in "$dir"/discgym-"$version"-*; do
  case "${f##*/}" in
    *.cdx.json) ;;
    *linux*.tar.gz) [ -z "$linux" ] || fail "more than one Linux archive"; linux="$f" ;;
    *windows*.zip) [ -z "$windows" ] || fail "more than one Windows archive"; windows="$f" ;;
    *) fail "unexpected file ${f##*/}" ;;
  esac
done
[ -n "$linux" ] || fail "no Linux archive discgym-$version-*linux*.tar.gz"
[ -n "$windows" ] || fail "no Windows archive discgym-$version-*windows*.zip"

# Linux archive.
name="$(basename "$linux" .tar.gz)"
listing="$(tar --numeric-owner -tvzf "$linux")" || fail "${linux##*/}: not a readable tar.gz"
owners="$(echo "$listing" | awk '{ print $2 }' | sort -u)"
[ "$owners" = "0/0" ] || fail "${linux##*/}: owner must be 0/0, found: $owners"
tar -C "$tmp" -xzf "$linux" || fail "${linux##*/}: cannot extract"
expect_files "$tmp/$name" discgym README.md LICENSE-MIT LICENSE-APACHE CHANGELOG.md
bin="$tmp/$name/discgym"
out="$("$bin" --version)" || fail "discgym --version failed"
[ "$out" = "discgym $pkg_version" ] || fail "discgym --version printed '$out', expected 'discgym $pkg_version'"
ok "$out"
out="$("$bin" replay "$recording")" || fail "discgym replay $recording failed"
[ -n "$out" ] || fail "discgym replay printed nothing"
ok "replay: $(echo "$out" | head -n1)"
# Required (non-weak) symbol versions from the ELF version references; weak references
# (flag 0x02) do not stop the binary from starting on an older glibc.
elf="$(objdump -p "$bin")" || fail "objdump -p failed on the Linux binary"
need="$(echo "$elf" | sed -n '/^Version References:/,$p' |
  awk '$2 != "0x02" && $4 ~ /^GLIBC_[0-9]/ { sub(/^GLIBC_/, "", $4); print $4 }' | sort -u -V | tail -n1)"
[ -n "$need" ] || fail "no GLIBC version references found in the Linux binary"
if [ "$(printf '%s\n%s\n' "$need" "$glibc_max" | sort -V | tail -n1)" != "$glibc_max" ]; then
  fail "Linux binary needs glibc $need, more than the documented $glibc_max (scripts/versions.sh);" \
    "build it on an older system, e.g. in the build container: make CONTAINER=1 dist"
fi
ok "needs glibc $need (limit $glibc_max)"

# Windows archive.
name="$(basename "$windows" .zip)"
"$python" -m zipfile -t "$windows" >/dev/null || fail "${windows##*/}: not a valid zip"
"$python" -m zipfile -e "$windows" "$tmp" || fail "${windows##*/}: cannot extract"
expect_files "$tmp/$name" discgym.exe README.md LICENSE-MIT LICENSE-APACHE CHANGELOG.md
exe="$tmp/$name/discgym.exe"
[ "$(head -c 2 "$exe")" = MZ ] || fail "discgym.exe has no MZ header"
pe_objdump=objdump
command -v x86_64-w64-mingw32-objdump >/dev/null 2>&1 && pe_objdump=x86_64-w64-mingw32-objdump
pe="$("$pe_objdump" -p "$exe")" || fail "$pe_objdump -p cannot read discgym.exe"
echo "$pe" | grep -q 'file format pei-x86-64' || fail "discgym.exe is not a PE32+ x86-64 file"
dlls="$(echo "$pe" | sed -n 's/^[[:space:]]*DLL Name: *//p' | tr 'A-Z' 'a-z' | sort -u)"
[ -n "$dlls" ] || fail "no imports found in discgym.exe"
# Never: the Visual C++ and MinGW runtimes. msvc builds link the CRT statically
# (.cargo/config.toml), so they must not import the Universal CRT either.
runtime='vcruntime|msvcp|concrt|libgcc|libwinpthread|libstdc'
case "$name" in *-msvc) runtime="$runtime|api-ms-win-crt-|ucrtbase" ;; esac
bad="$(echo "$dlls" | grep -E "^($runtime)" || true)"
[ -z "$bad" ] || fail "discgym.exe needs runtime DLLs users may not have: $(echo "$bad" | tr '\n' ' ')"
ok "discgym.exe PE32+, imports: $(echo "$dlls" | tr '\n' ' ')"

# SBOMs: one per archive, for its target.
expect_files "$dir" THIRD_PARTY_LICENSES.txt
for archive in "$linux" "$windows"; do
  base="${archive##*/}"; base="${base%.tar.gz}"; base="${base%.zip}"
  target="${base#discgym-"$version"-}"
  sbom="$dir/$base.cdx.json"
  [ -f "$sbom" ] || fail "no SBOM $base.cdx.json for ${archive##*/}"
  "$python" - "$sbom" "$target" <<'PY' || fail "$base.cdx.json is not a valid SBOM for $target"
import json
import sys

path, target = sys.argv[1:3]
bom = json.load(open(path))
assert bom["bomFormat"] == "CycloneDX", "bomFormat"
assert bom["specVersion"] == "1.6", "specVersion"
assert bom["metadata"]["component"]["name"] == "discgym", "component"
props = {p["name"]: p["value"] for p in bom["metadata"].get("properties", [])}
assert props.get("cdx:rustc:sbom:target:triple") == target, f"target {props}"
names = {c["name"] for c in bom.get("components", [])}
if "windows" in target:
    assert "hidapi" in names, "Windows SBOM without hidapi"
print(f"  ok: {path.rsplit('/', 1)[-1]}: CycloneDX {bom['specVersion']}, {len(names)} components")
PY
done
n="$(ls "$dir"/*.cdx.json | wc -l)"
[ "$n" -eq 2 ] || fail "expected 2 SBOMs, found $n"

# No host paths or user names (the build folder, and a home folder under /home or /Users).
home=""
case "${HOME:-}" in /home/?* | /Users/?*) home="$HOME" ;; esac
for f in "$dir"/*.txt "$dir"/*.json "$dir"/SHA256SUMS; do
  # Project paths only: a short root such as /src also appears in licence URLs.
  ! grep -qF -e "$root/crates" -e "file://$root" "$f" || fail "${f##*/} contains the build folder path $root"
  [ -z "$home" ] || ! grep -qF -e "$home/" "$f" || fail "${f##*/} contains the home folder path $home"
done
ok "no host paths"

echo "verify-dist: all checks passed"
