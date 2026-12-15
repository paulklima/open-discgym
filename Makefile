# SPDX-License-Identifier: MIT OR Apache-2.0
# open-discgym - build targets. Run `make` or `make help` for the list.
#
# Every target runs with a lower CPU priority (nice level 10), so the machine stays
# usable while building. Override: `make NICE= build` (normal priority) or `make NICE_LEVEL=15 ...`.
#
# Build container: when a tool is missing on this machine, every target runs in the build
# container (container/Containerfile, via scripts/in-container.sh), so the host only needs
# podman or docker. Force it with `make CONTAINER=1 ...`, or run natively with `CONTAINER=0`.
# dist, all and fresh always use the container unless CONTAINER=0 is given: release
# binaries are built in Debian 12 for the glibc limit (scripts/versions.sh).

NICE_LEVEL ?= 10
NICE       ?= nice -n $(NICE_LEVEL)
WIN_TARGET := x86_64-pc-windows-gnu
# Everything scripts/check.sh and scripts/release-local.sh need; one missing -> container.
TOOLS      := cargo rustc cargo-deny cargo-about cargo-cyclonedx ruff python3 objdump gzip x86_64-w64-mingw32-gcc
MISSING     = $(foreach t,$(TOOLS),$(if $(shell command -v $(t)),,$(t))) \
              $(if $(shell python3 -c 'import pytest' 2>/dev/null && echo ok),,pytest) \
              $(if $(wildcard $(shell RUSTUP_AUTO_INSTALL=0 rustc --print sysroot 2>/dev/null)/lib/rustlib/$(WIN_TARGET)),,rust-target:$(WIN_TARGET))
# Release dry run: the container unless CONTAINER was given explicitly (or we are inside it).
DIST_CONTAINER := $(if $(DISCGYM_BUILD_CONTAINER),0,$(if $(filter command line environment,$(origin CONTAINER)),$(CONTAINER),1))
DIST_IN    := $(if $(filter 1,$(DIST_CONTAINER)),scripts/in-container.sh)
CONTAINER  ?= $(if $(DISCGYM_BUILD_CONTAINER),0,$(if $(strip $(MISSING)),1,0))
IN         := $(if $(filter 1,$(CONTAINER)),scripts/in-container.sh)
CARGO      := $(IN) $(NICE) cargo
PYTHON     := $(IN) $(NICE) python3
# Natively without ruff, ruff steps are skipped with a warning (as in scripts/check.sh).
RUFF       = $(if $(IN)$(shell command -v ruff),$(IN) $(NICE) ruff,@echo "warning: ruff not installed, skipped: ruff")
RECORDING  ?= recordings/stops-20261211-174455.csv

.DEFAULT_GOAL := help
.PHONY: help check fmt fmt-check lint test test-rust test-python deny build release windows \
        run-replay dist test-gates versions golden filter-study clean distclean all fresh container shell

help: ## show this list
	@echo "open-discgym - make targets (all run with nice level $(NICE_LEVEL)$(if $(IN), in the build container)):"
	@grep -E '^[a-z-]+:.*## ' $(MAKEFILE_LIST) | awk -F':.*## ' '{printf "  %-14s %s\n", $$1, $$2}'

check: ## all checks, the same as CI (fmt, clippy, tests, deny, ruff, pytest)
	$(IN) $(NICE) scripts/check.sh

fmt: ## format Rust and Python code
	$(CARGO) fmt --all
	$(RUFF) format .

fmt-check: ## check formatting only
	$(CARGO) fmt --all --check
	$(RUFF) format --check .

lint: ## clippy (warnings are errors) and ruff
	$(CARGO) clippy --locked --workspace --all-targets --all-features -- -D warnings
	$(RUFF) check .

test: test-rust test-python ## all tests (Rust and Python)

test-rust: ## Rust tests
	$(CARGO) test --locked --workspace

test-python: ## Python tests
	$(PYTHON) -m pytest -q tests

deny: ## dependency check: licences, advisories, sources
	$(CARGO) deny --locked check

build: ## debug build
	$(CARGO) build --locked --workspace

release: ## optimised build for Linux (target/release/discgym)
	$(CARGO) build --locked --release -p discgym

windows: ## optimised Windows build (target/x86_64-pc-windows-gnu/release/discgym.exe)
	$(CARGO) build --locked --release --target $(WIN_TARGET) -p discgym

run-replay: ## replay a recording: make run-replay RECORDING=recordings/<file>.csv
	$(CARGO) run --locked -p discgym -- replay $(RECORDING)

dist: ## release dry run in the build container: archives, licences, SBOMs, SHA256SUMS in dist/ (VERSION=vX.Y.Z: strict)
	$(DIST_IN) $(NICE) scripts/release-local.sh $(VERSION)

test-gates: ## prove that check.sh, versions.sh and verify-dist.sh fail on bad input
	$(IN) $(NICE) scripts/test-gates.sh

versions: ## tool versions (single source) and check that every copy agrees
	$(IN) scripts/versions.sh
	$(IN) scripts/versions.sh --check

golden: ## regenerate the Rust golden values from the Python reference
	$(PYTHON) crates/discgym-core/tests/data/make_golden.py

filter-study: ## rerun the filter study (table + docs/img/filter-study.png)
	$(PYTHON) tools/analysis/filter_study.py --plot docs/img/filter-study.png

all: ## everything: all checks and tests, Linux binary (target/release), Windows build, release dry run (dist/)
	$(MAKE) dist

fresh: ## from zero: distclean, then all (rebuilds the build image too)
	$(MAKE) distclean
	$(MAKE) all

clean: ## remove build output (target/, dist/)
	rm -rf target dist

distclean: clean ## clean + remove the build container images and the container cargo cache
	scripts/in-container.sh --clean

container: ## build or update the build container image (needs podman or docker)
	scripts/in-container.sh true

shell: ## open a shell in the build container
	scripts/in-container.sh bash
