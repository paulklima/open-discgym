# Contributing to open-discgym

Thanks for your interest! open-discgym is free software for the USB version of the MFT Challenge Disc. Please read [`docs/roadmap.md`](docs/roadmap.md) for the scope first: live view, recording with analysis, games and joystick mode. Exercise programmes and support for other boards are out of scope for now.

## Ground rules

- **English** everywhere: code, comments, docs, commit messages.
- **No vendor files:** no binaries, extracted or decompiled files, graphics, sounds, texts or code from the manufacturer's software. Device knowledge is described in our own words in [`docs/protocol.md`](docs/protocol.md).
- **Not a medical device:** values are personal trend values, not norms or diagnoses. Word outputs accordingly.
- **Testing with the board:** tilt it **by hand**. Never stand on it to test software.
- **Testable without hardware:** new code needs tests that replay recordings from `recordings/`. A replay is not the board: say so when something was only tested on recordings.
- **No personal data** in issues, commits or recordings.

## Workflow

- Branches follow git-flow: `main` holds releases, `develop` is the integration branch. Branch `feature/<name>` from `develop` and open the pull request against `develop`.
- Keep commits focused; describe *why* in the commit message.
- Add an entry under `[Unreleased]` in [`CHANGELOG.md`](CHANGELOG.md) for user-visible changes.

## Checks

Run all checks locally before opening a pull request:

```sh
make check        # or: scripts/check.sh
```

`make` lists all targets (build, windows, dist, …). They run with nice level 10 so the machine stays responsive; `make NICE= <target>` runs at normal priority.

**Build container:** if a tool is missing on your machine, `make` runs every target in the build container ([`container/Containerfile`](container/Containerfile), started by `scripts/in-container.sh`), so you only need podman or docker. Versions come from `rust-toolchain.toml` and the pins in `.casket/config.toml`; the image is rebuilt when they change. `make CONTAINER=1 <target>` forces the container, `make CONTAINER=0 <target>` runs natively, `make shell` opens a shell in it. `make all` runs everything (all checks and tests, Linux binary, Windows build, release dry run in `dist/`); `make fresh` does the same from zero: `make distclean` first removes `target/`, `dist/`, the build images and the container cargo cache. The container isolates the toolchain, it is **not a security boundary**: build scripts and proc macros of all dependencies run in it with network access and can write the project folder (`.git` is mounted read-only, so they cannot plant git hooks).

Release binaries require glibc ≥ 2.35 (Debian 12, Ubuntu 22.04 or newer). The limit is in `scripts/versions.sh` and checked by `scripts/verify-dist.sh` in `make dist` and in the release workflow. A binary built natively on a newer system usually needs more, so `make dist` fails there: use `make CONTAINER=1 dist`.

`scripts/check.sh` checks that tool versions agree (`scripts/versions.sh --check`), then runs `cargo fmt`, `cargo clippy -D warnings`, `cargo test`, `cargo deny`, `ruff check`, `ruff format --check` and `pytest` (including a check that the golden values are current). CI runs the same script on Linux, plus clippy and tests on Windows, coverage and pytest on Python 3.11 and 3.14. cargo-deny and ruff are skipped with a warning when not installed; everything else is required. CI and `make dist` set `DISCGYM_CHECK_STRICT=1`, which makes missing tools an error. `make test-gates` proves that each check fails on bad input (it injects a lint error, a failing test, broken archives and more into throwaway copies).

**Tool versions** have one source: `scripts/versions.sh` prints them (Rust and tools from the pins in `.casket/config.toml`; `rust-toolchain.toml` must agree) and `scripts/versions.sh --check` fails when a copy differs or a version is hard-coded in a workflow. Every download of a pinned tool (build container and CI) is checked against the SHA-256 in `container/sha256sums`, which is kept in this repository: a release asset replaced on the server is rejected even if its published `.sha256` was replaced too. The hashes were recorded from the upstream `.sha256` files when a version was pinned, so they protect against later changes, not against a compromise before that. To bump a tool: change its pin, add the new hashes to `container/sha256sums` (`scripts/versions.sh --check` lists the missing URLs) and run `make versions`. The build container's base image is pinned by digest; its Debian packages follow Debian 12 updates. The casket sandbox features (`.casket/features/`) still check downloads against the `.sha256` published next to them.

- **Rust:** toolchain pinned in `rust-toolchain.toml`. `unsafe` is forbidden. New dependencies must pass `cargo deny` (permissive licences only) and need a short justification in the pull request.
- **Python tools** (`tools/`): standard library only. numpy/scipy are fine for analysis scripts and test oracles.
- If you change the conversion in `tools/sensor/sensor.py`, regenerate the Rust golden values: `make golden`. `tests/test_golden.py` fails when they are out of date.

## Releases

Before tagging a release, run the local dry run of the release workflow:

```sh
make dist                    # or: make CONTAINER=1 dist; version vX.Y.Z-local
make dist VERSION=v0.1.0     # strict: the version must match Cargo.toml and CHANGELOG.md needs "## [0.1.0]"
```

It runs the release preflight and all checks, builds the Linux and Windows archives, `THIRD_PARTY_LICENSES.txt`, one CycloneDX SBOM per archive and `SHA256SUMS` into `dist/<version>/`, and verifies them with `scripts/verify-dist.sh` (version, replay, glibc limit, Windows imports, archive contents and owners, SBOM targets, no host paths). It uses the same scripts as the release workflow (`package.sh`, `metadata.sh`, `verify-dist.sh`); the remaining differences are the Windows build (gnu cross build here, msvc with static CRT on GitHub) and `gh release`. A failed run keeps the previous `dist/<version>/`.

**Dry run on GitHub:** run the "Release" workflow by hand (Actions, "Run workflow", on `develop` or a `release/*` branch); it also runs on every pull request into `main`. It does everything a tag push does (preflight, all CI checks, builds, SBOMs, verification) except creating the draft release, and keeps the verified files as the run artifact `release`. Only a pushed tag `vX.Y.Z` creates the draft release.

## Licence

By contributing you agree that your contribution is dual licensed under MIT OR Apache-2.0, as stated in the [README](README.md#license).
