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

**Build container:** if a tool is missing on your machine, `make` runs every target in the build container ([`container/Containerfile`](container/Containerfile), started by `scripts/in-container.sh`), so you only need podman or docker. Versions come from `rust-toolchain.toml` and the pins in `.casket/config.toml`; the image is rebuilt when they change. `make CONTAINER=1 <target>` forces the container, `make CONTAINER=0 <target>` runs natively, `make shell` opens a shell in it. `make all` runs everything (all checks and tests, Linux binary, Windows build, release dry run in `dist/`); `make fresh` does the same from zero: `make distclean` first removes `target/`, `dist/`, the build images and the container cargo cache. The Linux binary built there needs glibc ≥ 2.35 (the container is Debian 12, which ships 2.36; the binary runs on Ubuntu 22.04 or newer as well). Release binaries are built on GitHub's Ubuntu runner, not in this container.

It runs `cargo fmt`, `cargo clippy -D warnings`, `cargo test`, `cargo deny`, `ruff` and `pytest`, the same as CI. Tools that are not installed are skipped with a warning; CI runs them all.

- **Rust:** toolchain pinned in `rust-toolchain.toml`. `unsafe` is forbidden. New dependencies must pass `cargo deny` (permissive licences only) and need a short justification in the pull request.
- **Python tools** (`tools/`): standard library only. numpy/scipy are fine for analysis scripts and test oracles.
- If you change the conversion in `tools/sensor/sensor.py`, regenerate the Rust golden values: `python3 crates/discgym-core/tests/data/make_golden.py`.

## Releases

Before tagging a release, run the local dry run of the release workflow:

```sh
scripts/release-local.sh
```

It runs all checks, builds the Linux and Windows archives, `THIRD_PARTY_LICENSES.txt`, the CycloneDX SBOMs and `SHA256SUMS` into `dist/`, and verifies them.

### Release checklist

1. Milestone completion is done ([`docs/roadmap.md`](docs/roadmap.md#milestone-completion)): code review by area, goal and docs review, important findings fixed or deferred with a reason, retrospective held, host tests recorded in [`docs/testing.md`](docs/testing.md).
2. `release/X.Y.Z` from `develop`: the `CHANGELOG.md` section `[Unreleased]` becomes `[X.Y.Z] - YYYY-MM-DD`; `scripts/release-local.sh` passes.
3. Merge into `main` (`--no-ff`), tag `vX.Y.Z` on `main`, merge back into `develop`.
4. Push only `main`, `develop` and the explicit tag: `git push origin main develop` and `git push origin vX.Y.Z`. **Never** `git push --tags` or `git push --all`, so no other local refs are published.
5. Check the **draft** release built by the workflow: download its archives, verify `SHA256SUMS`, check the glibc floor of the Linux binary (`objdump -T discgym | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1`), and host-test it (add the entry to [`docs/testing.md`](docs/testing.md)) before publishing.

## Licence

By contributing you agree that your contribution is dual licensed under MIT OR Apache-2.0, as stated in the [README](README.md#license).
