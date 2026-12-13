# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- USB protocol documentation of the MFT Challenge Disc (`17b5:0010`) in our own words.
- Python tools: `mft_probe` (detect, HID descriptor, read), `mft_guided` (labelled recordings), `sensor` (read-only JSON host tool).
- Hand-tilted raw recordings as test fixtures.
- Rust workspace: `discgym-core` (report parsing, tilt in degrees, replay of recordings) and the `discgym` binary (placeholder with `replay`).
- `discgym-core` processing chain: One-Euro smoothing (chosen in a filter study), zero point that must be still **and** level, shock flag, "no data" status; tested against the recordings and independent Python references.
- `discgym replay` shows zero point, tilt range and shocks of a recording.
- `discgym-core` source layer: reports from the board (Linux hidraw read-only, Windows hidapi; reconnect after re-plugging), a recording at real-time pace or `sensor stream --raw` on stdin, delivered by a background thread over a channel. Cargo feature `hid` (default) for headless builds.
- `discgym live` (the board over USB) and `discgym live --replay <csv>`; `discgym live --stdin` now uses the source layer.
- Live view window (Bevy + bevy_egui): `discgym` opens it for the board, `discgym --replay <csv>` for a recording in a loop. Target with rings, level zone and edge ring, dot with a 2 s trace, clear status messages (no data, calibrating, not level), shock marker, side panel with values, report rate and "Recalibrate" (R); Esc quits. Untested on the board so far.
- Makefile (all targets at nice level 10) and a local release dry run (`make dist`).
- `tools/system/system-config.sh` (`make system-install/status/uninstall`): installs, checks and removes the udev rule; designed for further system configuration items.
- CI for Linux and Windows, release workflow with SBOM, third-party licences and checksums.
