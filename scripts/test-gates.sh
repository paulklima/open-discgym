#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Proves that the gates fail on bad input: scripts/check.sh, versions.sh,
# release-preflight.sh, container/fetch-tools.sh and verify-dist.sh. Every case runs in a
# throwaway copy of the project (or of the artefacts) and must exit non-zero for the
# expected reason; positive controls must pass. The project folder is not changed.
#
#   scripts/test-gates.sh                   everything (builds the release binaries if needed)
#   scripts/test-gates.sh --quick           script gates only, no Rust build (used by CI)
#   scripts/test-gates.sh --dist DIR VER    artefact gates on a verified folder DIR
#                                           (used by the release workflow on the real artefacts)
set -eu
cd "$(dirname "$0")/.."
repo="$(pwd)"

mode="${1:-full}"
case "$mode" in
  full | --quick) ;;
  --dist) [ $# -eq 3 ] || { echo "usage: $0 --dist DIR VERSION" >&2; exit 64; }
    dist_in="$(cd "$2" && pwd)"; dist_version="$3" ;;
  *) echo "usage: $0 [--quick | --dist DIR VERSION]" >&2; exit 64 ;;
esac

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
failures=0
cases=0

# The project as git sees it: tracked files plus new, not ignored ones (with working-tree
# changes). Never build output, private/, .claude/ or other ignored files. Without a usable
# git (a worktree inside the build container), a tar copy with the same folders excluded.
base="$work/base"
mkdir "$base"
if git -C "$repo" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  git -C "$repo" ls-files -z -co --exclude-standard >"$work/files"
  tar -C "$repo" --null -T "$work/files" --ignore-failed-read -cf "$work/base.tar" 2>/dev/null
else
  tar -C "$repo" --exclude=./target --exclude=./dist --exclude=./.git --exclude=./private \
    --exclude=./.claude --exclude='*/target' --exclude='*/__pycache__' --exclude='*/.pytest_cache' \
    --exclude='*/.ruff_cache' --exclude=./recordings/private -cf "$work/base.tar" .
fi
tar -C "$base" -xf "$work/base.tar"
rm -f "$work/base.tar" "$work/files"
[ -x "$base/scripts/check.sh" ] || { echo "test-gates: copying the project failed" >&2; exit 1; }
for d in private .claude target dist; do
  [ ! -e "$base/$d" ] || { echo "test-gates: $d/ must not be copied" >&2; exit 1; }
done
# A git repository, so ruff applies .gitignore in the copies as in the project.
if command -v git >/dev/null 2>&1; then git -C "$base" init -q --template=; fi
echo "test-gates: project copy $(du -sh "$base" | cut -f1) in $work"

fresh() { # -> path of a new copy of the project
  c="$(mktemp -d "$work/copy.XXXXXX")"
  cp -a "$base/." "$c/"
  echo "$c"
}

run_case() { # want(pass|fail) name pattern dir command...
  want="$1"; name="$2"; pattern="$3"; dir="$4"; shift 4
  cases=$((cases + 1))
  log="$work/case$cases.log"
  rc=0
  (cd "$dir" && "$@") >"$log" 2>&1 || rc=$?
  if [ "$want" = pass ]; then
    if [ "$rc" = 0 ]; then echo "  ok   $name (passes)"; return; fi
    echo "  FAIL $name: expected success, exit $rc" >&2
  elif [ "$rc" = 0 ]; then
    echo "  FAIL $name: the gate passed (exit 0) on bad input" >&2
  elif ! grep -qE -e "$pattern" "$log"; then
    echo "  FAIL $name: exit $rc, but not for the expected reason (/$pattern/)" >&2
  else
    echo "  ok   $name (exit $rc)"
    return
  fi
  sed 's/^/       | /' "$log" | tail -n 25 >&2
  failures=$((failures + 1))
}
expect_fail() { run_case fail "$@"; }
expect_pass() { n="$1"; d="$2"; shift 2; run_case pass "$n" "" "$d" "$@"; }

# Stubs for the cargo steps of check.sh, so its own logic is tested in seconds.
# CARGO_STUB_FAIL=<subcommand> makes that subcommand fail; `cargo deny` logs an [ERROR] with
# exit 0 (as when CARGO_HOME is not writable), coloured unless --color never is given.
stubs="$work/stubs"
mkdir "$stubs"
cat > "$stubs/cargo" <<'EOF'
#!/bin/sh
if [ "$1" = "${CARGO_STUB_FAIL:-}" ]; then echo "stub: cargo $1 failed"; exit 101; fi
if [ "$1" = deny ] && [ -n "${CARGO_STUB_DENY_ERROR:-}" ]; then
  case " $* " in
    *" --color never "*) echo "[ERROR] stub: failed to open the advisory database" ;;
    *) printf '[\033[31mERROR\033[0m] stub: failed to open the advisory database\n' ;;
  esac
fi
exit 0
EOF
printf '#!/bin/sh\nexit 0\n' > "$stubs/cargo-deny"
chmod +x "$stubs/cargo" "$stubs/cargo-deny"
stubbed() { PATH="$stubs:$PATH" "$@"; }
# PATH without any folder that has ruff (for the strict-mode case).

quick_gates() {
  command -v ruff >/dev/null 2>&1 || { echo "test-gates: ruff is needed to prove the ruff gates" >&2; exit 1; }

  echo "== scripts/check.sh (cargo stubbed)"
  expect_pass "check.sh, unchanged copy" "$base" stubbed scripts/check.sh

  c="$(fresh)"; printf 'import os\n' > "$c/tools/gate_lint.py"
  expect_fail "ruff lint error (unused import)" "F401" "$c" stubbed scripts/check.sh

  c="$(fresh)"; printf 'x = [1,2]\n' > "$c/tools/gate_format.py"
  expect_fail "ruff format error" "would be reformatted" "$c" stubbed scripts/check.sh

  c="$(fresh)"; printf 'def test_gate():\n    raise AssertionError("gate")\n' > "$c/tests/test_gate.py"
  expect_fail "failing pytest" "test_gate" "$c" stubbed scripts/check.sh

  c="$(fresh)"; sed -i 's/^STEP = 15/STEP = 14/' "$c/crates/discgym-core/tests/data/make_golden.py"
  expect_fail "golden values out of date" "out of date" "$c" stubbed scripts/check.sh

  c="$(fresh)"
  expect_fail "failing cargo test" "stub: cargo test failed" "$c" env CARGO_STUB_FAIL=test PATH="$stubs:$PATH" scripts/check.sh
  expect_fail "failing cargo clippy" "stub: cargo clippy failed" "$c" env CARGO_STUB_FAIL=clippy PATH="$stubs:$PATH" scripts/check.sh
  expect_fail "cargo deny [ERROR] with exit 0, colour on" "cargo deny reported an error" "$c" \
    env CARGO_STUB_DENY_ERROR=1 CARGO_TERM_COLOR=always PATH="$stubs:$PATH" scripts/check.sh
  expect_fail "strict mode without ruff" "ruff not installed" "$c" \
    env DISCGYM_CHECK_STRICT=1 RUFF=gate-no-such-ruff PATH="$stubs:$PATH" scripts/check.sh
  expect_fail "failing cargo fmt" "stub: cargo fmt failed" "$c" env CARGO_STUB_FAIL=fmt PATH="$stubs:$PATH" scripts/check.sh

  echo "== scripts/versions.sh --check"
  expect_pass "versions, unchanged copy" "$base" scripts/versions.sh --check
  c="$(fresh)"; sed -i 's/^channel = .*/channel = "1.0.0"/' "$c/rust-toolchain.toml"
  expect_fail "rust-toolchain.toml differs from the pin" "rust-toolchain.toml channel" "$c" scripts/versions.sh --check
  c="$(fresh)"; printf '# tool: %s@0.0.1\n' cargo-deny >> "$c/.github/workflows/ci.yml"
  expect_fail "hard-coded tool version in a workflow" "hard-coded cargo-deny" "$c" scripts/versions.sh --check
  c="$(fresh)"; sed -i '/ruff-x86_64/d' "$c/container/sha256sums"
  expect_fail "pinned download without SHA-256" "no SHA-256" "$c" scripts/versions.sh --check
  c="$(fresh)"; sed -i 's/glibc ≥ /glibc >= /g' "$c/README.md"
  expect_fail "documented glibc limit differs" "must state" "$c" scripts/versions.sh --check

  echo "== container/fetch-tools.sh (download stubbed)"
  fake="$work/fakecurl"; mkdir -p "$fake"
  cat > "$fake/curl" <<'EOF'
#!/bin/sh
# Writes a tampered file to the -o target.
while [ $# -gt 0 ]; do case "$1" in -o) echo tampered > "$2"; shift 2 ;; *) shift ;; esac; done
EOF
  chmod +x "$fake/curl"
  expect_fail "download with a wrong SHA-256" "SHA-256 mismatch" "$base" \
    env PATH="$fake:$PATH" container/fetch-tools.sh install "$work/fetched" "$(scripts/versions.sh ruff)"
  expect_fail "version without a recorded SHA-256" "no SHA-256" "$base" \
    env PATH="$fake:$PATH" container/fetch-tools.sh install "$work/fetched" ruff=0.0.1

  echo "== scripts/release-local.sh keeps the previous dist/ on failure (tools stubbed)"
  rstubs="$work/release-stubs"
  mkdir -p "$rstubs" "$work/sysroot/lib/rustlib/x86_64-pc-windows-gnu"
  cp "$stubs/cargo" "$stubs/cargo-deny" "$rstubs/"
  for t in cargo-about cargo-cyclonedx x86_64-w64-mingw32-gcc; do printf '#!/bin/sh\nexit 0\n' > "$rstubs/$t"; done
  printf '#!/bin/sh\ncase "$1" in --print) echo "%s" ;; -vV) echo "host: x86_64-unknown-linux-gnu" ;; esac\n' \
    "$work/sysroot" > "$rstubs/rustc"
  # An old host glibc, so the early glibc check passes and the build itself fails.
  printf '#!/bin/sh\necho "glibc 2.17"\n' > "$rstubs/getconf"
  chmod +x "$rstubs"/*
  pkg="$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)"
  c="$(fresh)"; mkdir -p "$c/dist/v$pkg-local"; echo previous > "$c/dist/v$pkg-local/marker"
  # The stub cargo builds nothing, so packaging fails after the staging folder exists.
  expect_fail "release-local with a failing build" "target/release/discgym" "$c" \
    env PATH="$rstubs:$PATH" scripts/release-local.sh
  cases=$((cases + 1))
  left="$(cd "$c/dist" && ls -A | grep -v -x -e "v$pkg-local" || true)"
  if [ "$(cat "$c/dist/v$pkg-local/marker" 2>/dev/null)" = previous ] && [ -z "$left" ]; then
    echo "  ok   previous dist/v$pkg-local kept, no staging leftovers"
  else
    echo "  FAIL previous dist/v$pkg-local changed or leftovers: $left" >&2
    failures=$((failures + 1))
  fi

  newglibc="$work/new-glibc"; mkdir -p "$newglibc"
  printf '#!/bin/sh\necho "glibc 9.99"\n' > "$newglibc/getconf"; chmod +x "$newglibc/getconf"
  expect_fail "release-local natively on a newer glibc stops before building" "this system has glibc 9.99" "$c" \
    env -u DISCGYM_BUILD_CONTAINER PATH="$newglibc:$rstubs:$PATH" scripts/release-local.sh

  echo "== scripts/release-preflight.sh"
  pkg="$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)"
  c="$(fresh)"; sed -i "s/^## \[Unreleased\].*/&\n\n## [$pkg] - 2000-01-01/" "$c/CHANGELOG.md"
  expect_pass "tag v$pkg with CHANGELOG section" "$c" scripts/release-preflight.sh "v$pkg"
  expect_fail "tag does not match Cargo.toml" "does not match" "$c" scripts/release-preflight.sh "v$pkg.1"
  c="$(fresh)"; sed -i "/^## \[$pkg\]/d" "$c/CHANGELOG.md"
  expect_fail "CHANGELOG without a section" "no section" "$c" scripts/release-preflight.sh "v$pkg"
  expect_pass "dry run: CHANGELOG section missing is a warning" "$c" scripts/release-preflight.sh --dry-run "v$pkg"
  expect_fail "dry run: tag mismatch stays fatal" "does not match" "$c" scripts/release-preflight.sh --dry-run "v$pkg.1"
}

rust_gates() {
  echo "== scripts/check.sh with a failing Rust test (real cargo)"
  c="$(fresh)"
  cat > "$c/crates/discgym-core/tests/gate_fail.rs" <<'EOF'
//! Injected by scripts/test-gates.sh: scripts/check.sh must fail.

#[test]
fn gate_must_fail() {
    panic!("gate: injected failing test");
}
EOF
  # Shares target/ with the project, so dependencies are not built again.
  expect_fail "failing Rust test" "gate: injected failing test" "$c" env CARGO_TARGET_DIR="$repo/target" scripts/check.sh
}

# --- artefacts ---------------------------------------------------------------------------

sums() { (cd "$1" && rm -f SHA256SUMS && sha256sum -- * > SHA256SUMS); }

patch_dll() { # exe new-name: renames every long DLL name (import table included), NUL-padded
  python3 - "$1" "$2" <<'EOF'
import re
import sys

path, new = sys.argv[1], sys.argv[2].encode()
data = open(path, "rb").read()
data, n = re.subn(
    rb"[A-Za-z0-9_.-]{12,40}\.dll\x00", lambda m: new + b"\x00" * (len(m.group(0)) - len(new)), data, flags=re.I
)
if not n:
    sys.exit("no DLL name to patch")
open(path, "wb").write(data)
EOF
}

dist_gates() { # dir version
  good="$1"; version="$2"
  echo "== scripts/verify-dist.sh ($version)"
  expect_pass "verify-dist, unchanged artefacts" "$base" scripts/verify-dist.sh "$good" "$version"

  new() { rm -rf "$work/d"; cp -a "$good" "$work/d"; echo "$work/d"; }
  linux="$(cd "$good" && ls discgym-"$version"-*linux*.tar.gz)"
  windows="$(cd "$good" && ls discgym-"$version"-*windows*.zip)"
  lname="${linux%.tar.gz}"; wname="${windows%.zip}"
  unpack() { # dir -> unpacked archives in $work/u
    rm -rf "$work/u"; mkdir "$work/u"
    tar -C "$work/u" -xzf "$1/$linux"
    python3 -m zipfile -e "$1/$windows" "$work/u"
  }
  pack_linux() { # dir [owner]
    rm -f "$1/$linux"
    tar -C "$work/u" --owner="${2:-0}" --group="${2:-0}" --numeric-owner -czf "$1/$linux" "$lname"
  }
  pack_windows() { rm -f "$1/$windows"; (cd "$work/u" && python3 -m zipfile -c "$1/$windows" "$wname"); }

  d="$(new)"; unpack "$d"; echo "not a PE file" > "$work/u/$wname/discgym.exe"; pack_windows "$d"; sums "$d"
  expect_fail "discgym.exe is not a PE file" "no MZ header" "$base" scripts/verify-dist.sh "$d" "$version"

  d="$(new)"; unpack "$d"; printf 'MZ garbage' > "$work/u/$wname/discgym.exe"; pack_windows "$d"; sums "$d"
  expect_fail "discgym.exe with MZ but no PE" "cannot read discgym.exe|not a PE32\+" "$base" scripts/verify-dist.sh "$d" "$version"

  d="$(new)"; unpack "$d"; patch_dll "$work/u/$wname/discgym.exe" vcruntime140.dll
  pack_windows "$d"; sums "$d"
  expect_fail "discgym.exe imports vcruntime140.dll" "runtime DLLs" "$base" scripts/verify-dist.sh "$d" "$version"

  # msvc builds link the CRT statically, so even the Universal CRT must not be imported.
  case "$wname" in
    *-msvc)
      d="$(new)"; unpack "$d"; patch_dll "$work/u/$wname/discgym.exe" ucrtbase.dll
      pack_windows "$d"; sums "$d"
      expect_fail "msvc discgym.exe imports ucrtbase.dll" "runtime DLLs" "$base" scripts/verify-dist.sh "$d" "$version" ;;
  esac

  d="$(new)"; head -c 2000 "$good/$linux" > "$d/$linux"; sums "$d"
  expect_fail "truncated Linux archive" "$linux" "$base" scripts/verify-dist.sh "$d" "$version"

  d="$(new)"; head -c 2000 "$good/$windows" > "$d/$windows"; sums "$d"
  expect_fail "truncated Windows archive" "$windows" "$base" scripts/verify-dist.sh "$d" "$version"

  d="$(new)"; unpack "$d"; rm "$work/u/$lname/LICENSE-MIT"; pack_linux "$d"; sums "$d"
  expect_fail "file missing in the Linux archive" "LICENSE-MIT missing" "$base" scripts/verify-dist.sh "$d" "$version"

  d="$(new)"; unpack "$d"; pack_linux "$d" 1000; sums "$d"
  expect_fail "Linux archive with owner 1000" "owner must be 0/0" "$base" scripts/verify-dist.sh "$d" "$version"

  # A binary that prints the right version but whose replay fails (no pipefail in sh).
  d="$(new)"; unpack "$d"
  pkg="$("$work/u/$lname/discgym" --version)"
  printf '#!/bin/sh\n[ "$1" = --version ] && { echo "%s"; exit 0; }\necho "1 report"\nexit 3\n' "$pkg" > "$work/u/$lname/discgym"
  pack_linux "$d"; sums "$d"
  expect_fail "Linux binary whose replay fails" "replay .* failed" "$base" scripts/verify-dist.sh "$d" "$version"

  d="$(new)"; unpack "$d"
  printf '#!/bin/sh\necho "discgym 0.0.0"\n' > "$work/u/$lname/discgym"; pack_linux "$d"; sums "$d"
  expect_fail "Linux binary with the wrong version" "--version printed" "$base" scripts/verify-dist.sh "$d" "$version"

  c="$(fresh)"; sed -i 's/^GLIBC_MAX=.*/GLIBC_MAX="2.2"/' "$c/scripts/versions.sh"
  expect_fail "Linux binary needs a newer glibc than allowed" "needs glibc" "$c" scripts/verify-dist.sh "$good" "$version"

  d="$(new)"; echo tampered >> "$d/THIRD_PARTY_LICENSES.txt"
  expect_fail "file changed after SHA256SUMS" "does not match" "$base" scripts/verify-dist.sh "$d" "$version"

  d="$(new)"; echo extra > "$d/extra.txt"
  expect_fail "file not in SHA256SUMS" "not in SHA256SUMS" "$base" scripts/verify-dist.sh "$d" "$version"

  d="$(new)"; rm "$d/$wname.cdx.json"; sums "$d"
  expect_fail "SBOM missing for the Windows archive" "no SBOM" "$base" scripts/verify-dist.sh "$d" "$version"

  d="$(new)"; cp "$d/$lname.cdx.json" "$d/$wname.cdx.json"; sums "$d"
  expect_fail "Windows SBOM describes the Linux build" "not a valid SBOM" "$base" scripts/verify-dist.sh "$d" "$version"

  d="$(new)"; echo "built in $base/crates/discgym" >> "$d/THIRD_PARTY_LICENSES.txt"; sums "$d"
  expect_fail "host path in an artefact" "build folder path" "$base" scripts/verify-dist.sh "$d" "$version"

  d="$(new)"; echo "cache in /home/gate-user/.cargo" >> "$d/THIRD_PARTY_LICENSES.txt"; sums "$d"
  expect_fail "home folder path in an artefact" "home folder path" "$base" \
    env HOME=/home/gate-user scripts/verify-dist.sh "$d" "$version"
}

build_dist() { # -> verified artefacts in $work/dist, version v<pkg>-gates
  pkg="$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)"
  v="v$pkg-gates"
  echo "== building artefacts for the verify-dist cases ($v)"
  cargo build --locked --release -p discgym
  cargo build --locked --release --target x86_64-pc-windows-gnu -p discgym
  scripts/package.sh x86_64-unknown-linux-gnu "$v" "$work/dist" target/release/discgym
  scripts/package.sh x86_64-pc-windows-gnu "$v" "$work/dist" target/x86_64-pc-windows-gnu/release/discgym.exe
  scripts/metadata.sh "$v" "$work/dist" x86_64-unknown-linux-gnu x86_64-pc-windows-gnu >/dev/null
  sums "$work/dist"
  dist_version="$v"
}

case "$mode" in
  --quick) quick_gates ;;
  --dist) dist_gates "$dist_in" "$dist_version" ;;
  full)
    quick_gates
    rust_gates
    build_dist
    # This host's glibc may be newer than the release limit (the release builds in the
    # build container); the limit itself is covered by its own case above.
    need="$(objdump -p target/release/discgym | sed -n '/^Version References:/,$p' |
      awk '$2 != "0x02" && $4 ~ /^GLIBC_[0-9]/ { sub(/^GLIBC_/, "", $4); print $4 }' | sort -u -V | tail -n1)"
    sed -i "s/^GLIBC_MAX=.*/GLIBC_MAX=\"$need\"/" "$base/scripts/versions.sh"
    dist_gates "$work/dist" "$dist_version" ;;
esac

echo
if [ "$failures" -gt 0 ]; then
  echo "test-gates: $failures of $cases cases FAILED" >&2
  exit 1
fi
echo "test-gates: all $cases cases behaved as expected"
