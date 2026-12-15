#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Runs all checks; CI runs this script too. Usage: scripts/check.sh  (from anywhere in the repo)
# cargo-deny and ruff are skipped with a warning when not installed; everything else is required.
# DISCGYM_CHECK_STRICT=1 (CI, release dry run) makes missing tools an error.
# RUFF names the ruff command (default ruff).
# scripts/test-gates.sh proves that each step fails on bad input.
set -eu
cd "$(dirname "$0")/.."

step() { printf '\n== %s\n' "$*"; }
have() { command -v "$1" >/dev/null 2>&1; }
skip() {
  if [ "${DISCGYM_CHECK_STRICT:-0}" = 1 ]; then echo "error: $1 not installed (DISCGYM_CHECK_STRICT=1)" >&2; exit 1; fi
  echo "warning: $1 not installed, skipped"
}

step "versions";     scripts/versions.sh --check
step "cargo fmt";    cargo fmt --all --check
step "cargo clippy"; cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
step "cargo test";   cargo test --locked --workspace
# Code behind cfg(windows) is not compiled on Linux: lint it for the Windows target too when
# its standard library and the mingw linker are installed (sandbox, build container). CI's
# Windows job lints it natively, so a missing target is only a warning, even in strict mode.
if [ -d "$(rustc --print sysroot)/lib/rustlib/x86_64-pc-windows-gnu" ] && have x86_64-w64-mingw32-gcc; then
  step "cargo clippy (Windows target)"
  cargo clippy --locked --workspace --all-targets --all-features --target x86_64-pc-windows-gnu -- -D warnings
else echo "warning: Rust std or mingw for x86_64-pc-windows-gnu not installed, Windows clippy skipped"; fi
if have cargo-deny; then
  step "cargo deny"
  # cargo deny can log an [ERROR] and still exit 0 (e.g. when CARGO_HOME is not writable).
  # --color never: with colour, the level is printed as [<escape>ERROR<escape>].
  out="$(cargo deny --color never --locked check 2>&1)" || { echo "$out"; exit 1; }
  echo "$out"
  case "$out" in *"[ERROR]"*) echo "cargo deny reported an error"; exit 1;; esac
else skip cargo-deny; fi
# Separate commands: in `a && b`, a failing `a` does not stop a `set -e` script.
ruff="${RUFF:-ruff}"
if have "$ruff"; then
  step "ruff check";  "$ruff" check .
  step "ruff format"; "$ruff" format --check .
else skip ruff; fi
step "pytest";       python3 -m pytest -q tests

printf '\nAll checks passed.\n'
