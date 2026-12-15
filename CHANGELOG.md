# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-15

### Added

- USB protocol documentation of the MFT Challenge Disc (`17b5:0010`) in our own words.
- Python tools: `mft_probe` (detect, HID descriptor, read), `mft_guided` (labelled recordings), `sensor` (read-only JSON host tool).
- Hand-tilted raw recordings as test fixtures.
- Rust workspace: `discgym-core` (report parsing, tilt in degrees, replay of recordings) and the `discgym` binary.
- `discgym-core` processing chain: One-Euro smoothing on report times (chosen in a filter study), zero point that must be still **and** level, shock flag relative to the zero point (no false shocks on floors tilted up to 5°; a shock never enters the smoothed value), "no data" status; tested against the recordings and independent Python references. Invalid parameters are corrected and reported; bad recordings give clear errors instead of panics.
- `discgym replay` shows zero point, tilt range and shocks of a recording; shock frames and readings above the mechanical stop are left out of the range and counted.
- `discgym-core` source layer: reports from the board (Linux hidraw read-only, Windows hidapi; reconnect after re-plugging), a recording at real-time pace or `sensor stream --raw` on stdin, delivered by a background thread over a channel. Cargo feature `hid` (default) for headless builds.
- `discgym live` (the board over USB) and `discgym live --replay <csv>`; `discgym live --stdin` now uses the source layer.
- Live view window (Bevy + bevy_egui): `discgym` opens it for the board, `discgym --replay <csv>` for a recording in a loop. Target with rings, level zone and edge ring, dot with a 2 s trace, clear status messages (no data, calibrating, not level), shock marker, side panel with values, report rate and "Recalibrate" (R); Esc quits. Tested on the board by hand on Linux.
- Makefile (all targets at nice level 10) and a local release dry run (`make dist`). Build container (`container/Containerfile`, Debian 12): `make dist`, `make all` and `make fresh` always use it, other targets when a tool is missing, so a host only needs podman or docker. `make distclean` also removes the build images.
- `discgym system status | install | uninstall` (Linux): installs, checks and removes the udev rule for access without root. The rule is embedded in the binary; installed files carry a "Managed by open-discgym" header and only files open-discgym owns are replaced or removed. `status` reports not installed / up to date / outdated / not ours / legacy files and whether the board is readable (exit code 1 if something needs action). The root part is one script with a fixed `PATH`, an empty environment and the rule content inline (root reads no user-writable file), written atomically; `--dry-run` prints it; udev is re-triggered for the board only, so usually no re-plug is needed. Designed for further system files. Host-tested on Linux.
- "System" section in the live view window (Linux): the same status, "Check", "Install / update" and "Uninstall"; shows the whole root script (including the rule content) before running it with one `pkexec` password dialog, or the terminal command if `pkexec` is missing.
- README: "Getting started (release download)" for users.
- CI for Linux and Windows, release workflow with SBOM per download, third-party licences and checksums. Before the draft release it checks tag against version, the CHANGELOG section, all CI checks and the built files (glibc ≥ 2.35 for Linux, static CRT for Windows); a manual run is a dry run.
- Gate tests (`make test-gates`): every check is shown to fail on deliberately broken input. Tool versions have one source (`scripts/versions.sh`), downloads are verified against hashes in the repository.
- Docs: requirements and Windows SmartScreen note in the README, host test log (`docs/testing.md`), release checklist and milestone completion steps (review and retrospective).
- Windows build (**experimental**: builds, untested on the board; the board needs no driver).

### Changed

- `sensor` exits with 64 on usage errors; `mft_probe --read` gives clear errors instead of tracebacks.
- A permission error on Linux points to `discgym system install` (and in the window to the "System" section); `tools/sensor/grant-access.sh` stays the temporary alternative.
- The udev rule file starts with a "Managed by open-discgym" line and names `discgym system` instead of the removed shell script.
- Release binaries are fully stripped (`strip = true`): Linux 62 → 43 MB, Windows (gnu) 54 → 37 MB.
- Removed `tools/system/system-config.sh` and the `make system-*` targets (replaced by `discgym system`; never released).

[Unreleased]: https://github.com/paulklima/open-discgym/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/paulklima/open-discgym/releases/tag/v0.1.0
