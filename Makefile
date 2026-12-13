# open-discgym - build targets. Run `make` or `make help` for the list.
#
# Every target runs with a lower CPU priority (nice level 10), so the machine stays
# usable while building. Override: `make NICE= build` (normal priority) or `make NICE_LEVEL=15 ...`.

NICE_LEVEL ?= 10
NICE       ?= nice -n $(NICE_LEVEL)
CARGO      := $(NICE) cargo
PYTHON     := $(NICE) python3
WIN_TARGET := x86_64-pc-windows-gnu
RECORDING  ?= recordings/stops-20261211-174455.csv

.DEFAULT_GOAL := help
.PHONY: help check fmt fmt-check lint test test-rust test-python deny build release windows \
        run-replay dist golden filter-study clean \
        system-status system-install system-uninstall

help: ## show this list
	@echo "open-discgym - make targets (all run with nice level $(NICE_LEVEL)):"
	@grep -E '^[a-z-]+:.*## ' $(MAKEFILE_LIST) | awk -F':.*## ' '{printf "  %-14s %s\n", $$1, $$2}'

check: ## all checks, the same as CI (fmt, clippy, tests, deny, ruff, pytest)
	$(NICE) scripts/check.sh

fmt: ## format Rust and Python code
	$(CARGO) fmt --all
	$(NICE) ruff format .

fmt-check: ## check formatting only
	$(CARGO) fmt --all --check
	$(NICE) ruff format --check .

lint: ## clippy (warnings are errors) and ruff
	$(CARGO) clippy --locked --workspace --all-targets --all-features -- -D warnings
	$(NICE) ruff check .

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
	$(NICE) scripts/release-local.sh

golden: ## regenerate the Rust golden values from the Python reference
	$(PYTHON) crates/discgym-core/tests/data/make_golden.py

filter-study: ## rerun the filter study (table + docs/img/filter-study.png)
	$(PYTHON) tools/analysis/filter_study.py --plot docs/img/filter-study.png

system-status: ## Linux: is the udev rule installed, can this user read the board?
	tools/system/system-config.sh status

system-install: ## Linux: install the udev rule (asks for sudo; no re-plug needed)
	tools/system/system-config.sh install

system-uninstall: ## Linux: remove the udev rule again (asks for sudo)
	tools/system/system-config.sh uninstall

clean: ## remove build output (target/, dist/)
	$(CARGO) clean
	rm -rf dist
