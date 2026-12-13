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
| M2 | **Core library and live view** (functionality done on Linux, 2026-12-13; Windows experimental; completed with release v0.1.0) | A live view shows the tilt x/y in degrees. Zero-point calibration works. Runs without root on Linux (udev rule) and without a driver on Windows. Tested against recorded raw data, without a board; the live view was also tested by hand on the board on Linux ([`testing.md`](testing.md)). Windows builds but has not been tested on the board. Plus [milestone completion](#milestone-completion) for v0.1.0. |
| M3 | **Recording and analysis** | In this order: **(1) Data folder and recording format.** One data folder for everything the program stores (Linux `$XDG_DATA_HOME/open-discgym/`, by default `~/.local/share/open-discgym/`; Windows `%LOCALAPPDATA%\open-discgym\`, the local, non-roaming profile, so data stays on this computer) with `settings.toml` and `recordings/`. One documented, **versioned** recording format (`format_version` from the start; it does not inherit the older layouts in the repository's `recordings/`): raw reports plus program version, device (USB ID, product string), zero point, sample rate, filter parameters, start time and **structured, optional conditions** (duration preset, stance, eyes, free label), entered by the user or their physiotherapist or coach. Start/stop a recording from the live view. **(2) Summary values** with written definitions: duration, SD/RMS per axis, path length, mean angular velocity, time in a zone, time at the edge and edge contacts. Shock frames are excluded or flagged, never counted as tilt range or edge contact; the noise floor is reported alongside. Implemented in `discgym-core` and checked against a Python oracle. Shown after each recording and appended as one summary row. **(3) Backup and restore:** `discgym backup export/import` and buttons in the window: one `.zip` with a `manifest.json` (program version, format version, date, checksum per file); import verifies the checksums, migrates older formats (once a second format exists), saves a safety copy of the current state first and supports `--dry-run`. Plus [milestone completion](#milestone-completion). |
| M4 | **History** | One command produces a chart (PNG/PDF) of the summary values over the recordings, e.g. to discuss with a coach or physiotherapist. **Only recordings with identical stored conditions are compared**; the chart always shows the noise floor and the personal error band (see [`applications.md`](applications.md), B4/B5). Plus [milestone completion](#milestone-completion). |
| M5 | **Joystick mode** | The board appears as a virtual gamepad: Linux via uinput, Windows to be decided (needs a virtual-controller driver). A third-party game such as Neverball can be played with it, with adjustable dead zone and sensitivity. Before Windows-specific work (driver), the Windows build gets a hand test on the board. Plus [milestone completion](#milestone-completion). |
| M6 | **Own games** | Original tilt games (see [`applications.md`](applications.md), section D). Plus [milestone completion](#milestone-completion). |

The order is also the priority. M1 is the prerequisite for everything else. **Order of M4/M5 to be confirmed by the owner** (the review of 2026-12-13 suggests the Linux joystick before the history, because the history needs weeks of comparable recordings first).

**Why conditions are stored:** a trend only means something between recordings made the same way ([`research.md`](research.md), section 11, conclusion 2). open-discgym does not prescribe a protocol, but it stores the conditions of each recording and compares only like with like. Device and calibration data are stored per recording for the same reason (conclusion 12).

**Later / ideas (no milestone yet):** a local live stream (UDP, JSON) for external programs, see [`architecture.md`](architecture.md) ("Live stream, draft"); FIT export; a WebAssembly build.

## Milestone completion

A milestone or release is done only when, in addition to its criteria above:

1. an independent, deep code review, split by area, has been done;
2. a review against the project goal and for consistency of the docs with the code has been done;
3. all important findings are fixed or explicitly deferred with a written reason;
4. a retrospective of the development process has been held; its action items are checked at the next milestone (the notes are kept outside the repository);
5. the host tests are recorded in [`testing.md`](testing.md).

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
