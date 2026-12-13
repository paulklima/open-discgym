# open-discgym - build targets. Run `make` or `make help` for the list.
#
# Every target runs with a lower CPU priority (nice level 10), so the machine stays
# usable while building. Override: `make NICE= build` (normal priority) or `make NICE_LEVEL=15 ...`.
#
# Build container: when a tool is missing on this machine, every target runs in the build
# container (container/Containerfile, via scripts/in-container.sh), so the host only needs
# podman or docker. Force it with `make CONTAINER=1 ...`, or run natively with `CONTAINER=0`.

NICE_LEVEL ?= 10
NICE       ?= nice -n $(NICE_LEVEL)
TOOLS      := cargo cargo-deny cargo-about cargo-cyclonedx ruff x86_64-w64-mingw32-gcc
CONTAINER  ?= $(if $(DISCGYM_BUILD_CONTAINER),0,$(if $(strip $(foreach t,$(TOOLS),$(if $(shell command -v $(t)),,$(t)))),1,0))
IN         := $(if $(filter 1,$(CONTAINER)),scripts/in-container.sh)
CARGO      := $(IN) $(NICE) cargo
PYTHON     := $(IN) $(NICE) python3
# Natively without ruff, ruff steps are skipped with a warning (as in scripts/check.sh).
RUFF       = $(if $(IN)$(shell command -v ruff),$(IN) $(NICE) ruff,@echo "warning: ruff not installed, skipped: ruff")
WIN_TARGET := x86_64-pc-windows-gnu
RECORDING  ?= recordings/stops-20261211-174455.csv

.DEFAULT_GOAL := help
.PHONY: help check fmt fmt-check lint test test-rust test-python deny build release windows \
        run-replay dist golden filter-study clean distclean all fresh container shell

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

dist: ## local release dry run: archives, licences, SBOM, SHA256SUMS in dist/
	$(IN) $(NICE) scripts/release-local.sh

golden: ## regenerate the Rust golden values from the Python reference
	$(PYTHON) crates/discgym-core/tests/data/make_golden.py

filter-study: ## rerun the filter study (table + docs/img/filter-study.png)
	$(PYTHON) tools/analysis/filter_study.py --plot docs/img/filter-study.png

all: ## everything: all checks and tests, Linux binary, Windows build, release dry run (dist/)
	$(MAKE) release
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
