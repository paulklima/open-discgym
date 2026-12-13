# Roadmap

## Goal in one sentence

**Use the MFT Challenge Disc with open, local software on Linux and Windows: measure balance, follow personal trend values over weeks, and play tilt games, without the original vendor software.**

## Why

- **Open:** the software is open source; the protocol description in [`protocol.md`](protocol.md) is written in our own words.
- **Local:** all data stays on the user's computer. No account, no cloud.
- **Raw data:** recordings and session values are plain files (CSV) that anyone can inspect, re-evaluate and back up.
- **Linux and Windows:** the original software does not run on Linux. This project runs on both, and on Windows as a single `.exe` without installation.

## Milestones and how to tell they are reached

| # | Milestone | Done when … |
|---|---|---|
| M1 | **Protocol understood** (done) | [`protocol.md`](protocol.md) describes byte by byte what the board sends (and whether it needs a start command). Tilting forward, backward, left and right can be identified unambiguously in the raw data. The sample rate is known. |
| M2 | **Core library** | A live view shows the tilt x/y in degrees. Zero-point calibration works. Runs without root on Linux (udev rule) and without a driver on Windows. Tested against recorded raw data, without a board. |
| M3 | **Measurement mode "hold still"** | 30 s test, two-legged or single-leg (left/right), eyes open/closed. Result: path length, mean velocity, 95 % ellipse, time in target area. Every session is stored as one row in a CSV file. |
| M4 | **History** | One command produces a chart (PNG/PDF) of the values over the sessions, left and right separately, e.g. to discuss with a coach or physiotherapist. |
| M5 | **Joystick mode** | The board appears as a virtual joystick (Linux, uinput). Neverball can be played with it, with adjustable deadzone and sensitivity. |
| M6 | *(optional)* **Own games and further modes** | e.g. limits of stability in 8 directions, reaction, follow a track, blind mode, a small game of our own. |

The order is also the priority. M1 is the prerequisite for everything else.

## Out of scope

- **No clone of the vendor software.** No copies of its games, graphics, texts or score formulas, and no program that is essentially similar to it.
- **No redistribution of vendor files.** Nothing from the vendor software is checked into this repository.
- **No diagnoses, no norm values.** The values are personal trend values, for comparison with oneself only.
- **No training prescriptions.** The software does not decide what to train, for how long, or when to train on one leg.

## Framework rules

- **Training content, duration and single-leg stance are decided by a physiotherapist or coach**, not by the software.
- **Values are personal trend values**, not norms and not diagnoses. Outputs and documentation are worded accordingly.
- **This is not a medical device.**
- **Testing the software:** tilt the board **by hand**. Never stand on it for software tests.
- **No health data to external services.** Recordings and session files stay local.
