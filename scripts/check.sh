#!/bin/sh
# Runs the same checks as CI. Usage: scripts/check.sh  (from anywhere in the repo)
# Tools that are not installed (cargo-deny, ruff) are skipped with a warning; CI runs them all.
set -eu
cd "$(dirname "$0")/.."

step() { printf '\n== %s\n' "$*"; }
have() { command -v "$1" >/dev/null 2>&1; }

step "cargo fmt";    cargo fmt --all --check
step "cargo clippy"; cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
step "cargo test";   cargo test --locked --workspace
if have cargo-deny; then
  step "cargo deny"
  # cargo deny can log an [ERROR] and still exit 0 (e.g. when CARGO_HOME is not writable).
  out="$(cargo deny --locked check 2>&1)" || { echo "$out"; exit 1; }
  echo "$out"
  case "$out" in *"[ERROR]"*) echo "cargo deny reported an error"; exit 1;; esac
else echo "warning: cargo-deny not installed, skipped"; fi
if have ruff; then step "ruff"; ruff check . && ruff format --check .
else echo "warning: ruff not installed, skipped"; fi
step "pytest";       python3 -m pytest -q tests

printf '\nAll checks passed.\n'
