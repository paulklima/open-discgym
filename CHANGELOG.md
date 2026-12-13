# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- USB protocol documentation of the MFT Challenge Disc (`17b5:0010`) in our own words.
- Python tools: `mft_probe` (detect, HID descriptor, read), `mft_guided` (labelled recordings), `sensor` (read-only JSON host tool).
- Hand-tilted raw recordings as test fixtures.
- Rust workspace: `discgym-core` (report parsing, tilt in degrees, replay of recordings) and the `discgym` binary.
- `discgym-core` processing chain: One-Euro smoothing (chosen in a filter study), zero point that must be still **and** level, shock flag, "no data" status; tested against the recordings and independent Python references.
- `discgym replay` shows zero point, tilt range and shocks of a recording.
- `discgym-core` source layer: reports from the board (Linux hidraw read-only, Windows hidapi; reconnect after re-plugging), a recording at real-time pace or `sensor stream --raw` on stdin, delivered by a background thread over a channel. Cargo feature `hid` (default) for headless builds.
- `discgym live` (the board over USB) and `discgym live --replay <csv>`; `discgym live --stdin` now uses the source layer.
- Live view window (Bevy + bevy_egui): `discgym` opens it for the board, `discgym --replay <csv>` for a recording in a loop. Target with rings, level zone and edge ring, dot with a 2 s trace, clear status messages (no data, calibrating, not level), shock marker, side panel with values, report rate and "Recalibrate" (R); Esc quits. Tested on the board by hand on Linux.
- Makefile (all targets at nice level 10) and a local release dry run (`make dist`). Build container (`container/Containerfile`): when a tool is missing, `make` runs in it, so a host only needs podman or docker.
- `discgym system status | install | uninstall` (Linux): installs, checks and removes the udev rule for access without root. The rule is embedded in the binary, installed files carry a "Managed by open-discgym" header, `status` reports not installed / up to date / outdated / legacy files and whether the board is readable (exit code 1 if something needs action). Every `sudo` command is printed first, `--dry-run` only prints, udev is re-triggered so no re-plug is needed. Designed for further system files.
- "System" section in the live view window (Linux): the same status, "Check", "Install / update" and "Uninstall"; shows the commands before running them as root with one `pkexec` password dialog, or the terminal command if `pkexec` is missing.
- README: "Getting started (release download)" for users.
- CI for Linux and Windows, release workflow with SBOM, third-party licences and checksums.
- Windows build (**experimental**: builds, untested on the board; the board needs no driver).

### Changed

- A permission error on Linux points to `discgym system install` (and in the window to the "System" section); `tools/sensor/grant-access.sh` stays the temporary alternative.
- The udev rule file starts with a "Managed by open-discgym" line and names `discgym system` instead of the removed shell script.
- Release binaries are fully stripped (`strip = true`): Linux 62 → 43 MB, Windows (gnu) 54 → 37 MB.
- Removed `tools/system/system-config.sh` and the `make system-*` targets (replaced by `discgym system`; never released).
