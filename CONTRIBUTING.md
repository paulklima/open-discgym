# Contributing to open-discgym

Thanks for your interest! open-discgym is free software for the USB version of the MFT Challenge Disc. Please read [`docs/roadmap.md`](docs/roadmap.md) for the scope first: live view, recording with analysis, games and joystick mode. Exercise programmes and support for other boards are out of scope for now.

## Ground rules

- **English** everywhere: code, comments, docs, commit messages.
- **No vendor files:** no binaries, extracted or decompiled files, graphics, sounds, texts or code from the manufacturer's software. Device knowledge is described in our own words in [`docs/protocol.md`](docs/protocol.md).
- **Not a medical device:** values are personal trend values, not norms or diagnoses. Word outputs accordingly.
- **Testing with the board:** tilt it **by hand**. Never stand on it to test software.
- **Testable without hardware:** new code needs tests that replay recordings from `recordings/`. A replay is not the board: say so when something was only tested on recordings.
- **Host tests:** tests on a real host or with the board are recorded in [`docs/testing.md`](docs/testing.md). The README marks a feature ✅ only with an entry there.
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

**Build container:** if a tool is missing on your machine, `make` runs every target in the build container ([`container/Containerfile`](container/Containerfile), started by `scripts/in-container.sh`), so you only need podman or docker. Versions come from `rust-toolchain.toml` and the pins in `.casket/config.toml`; the image is rebuilt when they change. `make CONTAINER=1 <target>` forces the container, `make CONTAINER=0 <target>` runs natively (`dist`, `all` and `fresh` use the container by default, see below), `make shell` opens a shell in it. `make all` runs everything (all checks and tests, Linux binary, Windows build, release dry run in `dist/`); `make fresh` does the same from zero: `make distclean` first removes `target/`, `dist/`, the build images and the container cargo cache. The container isolates the toolchain, it is **not a security boundary**: build scripts and proc macros of all dependencies run in it with network access and can write the project folder (`.git` is mounted read-only, so they cannot plant git hooks).

Release binaries require glibc ≥ 2.35 (Debian 12, Ubuntu 22.04 or newer). They are built in the build container (Debian 12): `make dist`, `make all` and `make fresh` use it by default, and so does the release workflow. The limit is in `scripts/versions.sh` and checked by `scripts/verify-dist.sh`. A native build on a newer system needs more, so `make CONTAINER=0 dist` stops at once when the host glibc is newer than the limit. Raising the limit (a dependency needs a newer symbol) means changing `GLIBC_MAX` in `scripts/versions.sh` together with README and CONTRIBUTING (`scripts/versions.sh --check` enforces this).

`scripts/check.sh` checks that tool versions agree (`scripts/versions.sh --check`), then runs `cargo fmt`, `cargo clippy -D warnings`, `cargo test`, `cargo deny`, `ruff check`, `ruff format --check` and `pytest` (including a check that the golden values are current). CI runs the same script on Linux, plus clippy and tests on Windows, coverage and pytest on Python 3.11 and 3.14. cargo-deny and ruff are skipped with a warning when not installed; everything else is required. CI and `make dist` set `DISCGYM_CHECK_STRICT=1`, which makes missing tools an error. `make test-gates` proves that each check fails on bad input (it injects a lint error, a failing test, broken archives and more into throwaway copies).

**Tool versions** have one source: `scripts/versions.sh` prints them (Rust and tools from the pins in `.casket/config.toml`; `rust-toolchain.toml` must agree) and `scripts/versions.sh --check` fails when a copy differs or a version is hard-coded in a workflow. Every download of a pinned tool (build container and CI) is checked against the SHA-256 in `container/sha256sums`, which is kept in this repository: a release asset replaced on the server is rejected even if its published `.sha256` was replaced too. The hashes were recorded from the upstream `.sha256` files when a version was pinned, so they protect against later changes, not against a compromise before that. To bump a tool: change its pin, add the new hashes to `container/sha256sums` (`scripts/versions.sh --check` lists the missing URLs) and run `make versions`. The build container's base image is pinned by digest; its Debian packages follow Debian 12 updates. The casket sandbox features (`.casket/features/`) still check downloads against the `.sha256` published next to them.

- **Rust:** toolchain pinned in `rust-toolchain.toml`. `unsafe` is forbidden. New dependencies must pass `cargo deny` (permissive licences only) and need a short justification in the pull request.
- **Python tools** (`tools/`): standard library only. numpy/scipy are fine for analysis scripts and test oracles.
- If you change the conversion in `tools/sensor/sensor.py`, regenerate the Rust golden values: `make golden`. `tests/test_golden.py` fails when they are out of date.

## Releases

Before tagging a release, run the local dry run of the release workflow:

```sh
make dist                    # in the build container; version vX.Y.Z-local
make dist VERSION=v0.1.0     # strict: the version must match Cargo.toml and CHANGELOG.md needs "## [0.1.0]"
```

It runs the release preflight and all checks, builds the Linux and Windows archives, `THIRD_PARTY_LICENSES.txt`, one CycloneDX SBOM per archive and `SHA256SUMS` into `dist/<version>/`, and verifies them with `scripts/verify-dist.sh` (version, replay, glibc limit, Windows imports, archive contents and owners, SBOM targets, no host paths). It uses the same scripts as the release workflow (`package.sh`, `metadata.sh`, `verify-dist.sh`); the remaining differences are the Windows build (gnu cross build here, msvc with static CRT on GitHub) and `gh release`. A failed run keeps the previous `dist/<version>/`.

**Dry run on GitHub:** in the repository on GitHub, open Actions → "Release" → "Run workflow" and pick `develop` (or a `release/*` branch). It also runs on every pull request into `main`. It does everything a tag push does (preflight, all CI checks, builds, SBOMs, verification and its failure proof) except creating the draft release, and keeps the verified files as the run artifact `release`. A missing `## [X.Y.Z]` CHANGELOG section is only a warning in a dry run; on a tag push it stops the release. Only a pushed tag `vX.Y.Z` creates the draft release.

### Release checklist

1. Milestone completion is done ([`docs/roadmap.md`](docs/roadmap.md#milestone-completion)): code review by area, goal and docs review, important findings fixed or deferred with a reason, retrospective held, host tests recorded in [`docs/testing.md`](docs/testing.md).
2. `release/X.Y.Z` from `develop`: the `CHANGELOG.md` section `[Unreleased]` becomes `[X.Y.Z] - YYYY-MM-DD`; `make dist VERSION=vX.Y.Z` passes (strict: version and CHANGELOG section are checked); optionally run the GitHub dry run on the `release/X.Y.Z` branch.
3. Merge into `main` (`--no-ff`), tag `vX.Y.Z` on `main`, merge back into `develop`.
4. Push only `main`, `develop` and the explicit tag: `git push origin main develop` and `git push origin vX.Y.Z`. **Never** `git push --tags` or `git push --all`, so no other local refs are published.
5. Check the **draft** release built by the workflow: download its archives, verify `SHA256SUMS`, re-check the glibc floor of the downloaded Linux binary (`scripts/verify-dist.sh` already checked it in the workflow: `objdump -p discgym`, section "Version References", highest `GLIBC_` without flag 0x02), and host-test it (add the entry to [`docs/testing.md`](docs/testing.md)) before publishing.

## Licence

By contributing you agree that your contribution is dual licensed under MIT OR Apache-2.0, as stated in the [README](README.md#license).
