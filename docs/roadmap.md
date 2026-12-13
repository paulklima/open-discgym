# Roadmap

## Goal in one sentence

**Give the USB version of the MFT Challenge Disc (`17b5:0010`) open, local software for Linux and Windows: live view, recording with analysis, tilt games and use as a joystick.**

open-discgym is **not** a replacement for the vendor's current Bluetooth boards or mobile apps. It is meant for the older USB board, which is no longer actively supported.

## Why

- **Open:** the software is open source; the protocol description in [`protocol.md`](protocol.md) is written in our own words.
- **Local:** all data stays on the user's computer. No account, no cloud.
- **Raw data:** recordings and session values are plain files (CSV) that anyone can inspect, re-evaluate and back up.
- **Linux and Windows:** the original software does not run on Linux. This project runs on both, and on Windows as a single `.exe` without installation.

## Milestones and how to tell they are reached

| # | Milestone | Done when … |
|---|---|---|
| M1 | **Protocol understood** (done) | [`protocol.md`](protocol.md) describes byte by byte what the board sends (and whether it needs a start command). Tilting forward, backward, left and right can be identified unambiguously in the raw data. The sample rate is known. |
| M2 | **Core library** (done on Linux, 2026-12-13) | A live view shows the tilt x/y in degrees. Zero-point calibration works. Runs without root on Linux (udev rule) and without a driver on Windows. Tested against recorded raw data, without a board. |
| M3 | **Recording and analysis** (starts with the data folder and backup) | First: one data folder for everything the program stores (Linux `~/.local/share/open-discgym/`, Windows `%APPDATA%\open-discgym\`: `settings.toml`, `recordings/`) and `discgym backup export/import`: one `.zip` with a `manifest.json` (program version, format version, date, checksum per file); import verifies checksums, migrates older formats, saves the current state first, supports `--dry-run`. Then:  |
| M4 | **History** | One command produces a chart (PNG/PDF) of the summary values over the recordings, e.g. to discuss with a coach or physiotherapist. |
| M5 | **Joystick mode** | The board appears as a virtual gamepad: Linux via uinput, Windows to be decided (needs a virtual-controller driver). A third-party game such as Neverball can be played with it, with adjustable dead zone and sensitivity. |
| M6 | **Own games** | Original tilt games (see [`applications.md`](applications.md), section D). |

The order is also the priority. M1 is the prerequisite for everything else.

## Out of scope

- **No exercise programmes.** The software offers no exercises, training plans or tests to follow. It shows, records, analyses, plays and acts as a joystick. What someone trains is decided by them and their physiotherapist or coach.
- **No replacement for the vendor's current products.** Bluetooth boards and the mobile apps are not targeted.
- **No clone of the vendor software.** No copies of its games, graphics, texts or score formulas, and no program that is essentially similar to it.
- **No redistribution of vendor files.** Nothing from the vendor software is checked into this repository.
- **No diagnoses, no norm values.** The values are personal trend values, for comparison with oneself only.

## Framework rules

- **Training content, duration and single-leg stance are decided by a physiotherapist or coach**, not by the software.
- **Values are personal trend values**, not norms and not diagnoses. Outputs and documentation are worded accordingly.
- **This is not a medical device.**
- **Testing the software:** tilt the board **by hand**. Never stand on it for software tests.
- **No health data to external services.** Recordings and session files stay local.
