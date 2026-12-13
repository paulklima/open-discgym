# open-discgym

**Free, open software for the USB version of the MFT Challenge Disc** balance board (sensor `17b5:0010`, "Lunatone MFT Sensor"), for Linux and Windows:

- **live view** of the board's tilt,
- **recording** with open raw data (CSV) and **analysis** (personal trend values),
- **tilt games**,
- **joystick mode:** use the board as a gamepad in other games.

All local, no account, no cloud.

> **Status:** early. The USB protocol is understood and documented ([`docs/protocol.md`](docs/protocol.md)). The Python tools in `tools/` can read, record and replay the board. The main application (Rust, program name `discgym`) is being designed, see [`docs/architecture.md`](docs/architecture.md) and [`docs/roadmap.md`](docs/roadmap.md).

## Looking for software for the MFT Challenge Disc USB?

The official software and documentation are available from the manufacturer's [support page](https://www.mft-bodyteamwork.com/en/support). open-discgym is an independent alternative for the **older USB board**: open source, runs on Linux as well as Windows, keeps all data in plain files and adds a joystick mode.

It does **not** offer exercise programmes, and it is **not** meant to replace the manufacturer's current Bluetooth boards or mobile apps.

> **Not a medical device.** This is training and fitness software. All values are personal trend values, not norms and not diagnoses. What, how long and on which leg someone trains is decided by a physiotherapist or coach, not by this software.
>
> Not affiliated with, endorsed by or supported by the manufacturer. "MFT" and "Challenge Disc" are used only to describe compatibility.

## Supported hardware

| Hardware | Connection | Linux | Windows | Notes |
|---|---|---|---|---|
| **MFT Challenge Disc, USB version** (`17b5:0010`, "Lunatone MFT Sensor") | USB cable | ✅ supported | 🚧 planned | the board this project is for |
| MFT Challenge Disc 2.0 / Digital | Bluetooth | ❌ | ❌ | out of scope, use the manufacturer's app |
| Other MFT discs with a Bluetooth sensor (e.g. Fit Disc 2.0) | Bluetooth | ❌ | ❌ | out of scope |
| MFT discs without a sensor | – | – | – | nothing to read |
| Boards from other manufacturers | – | ❌ | ❌ | out of scope for now |

**Features for the USB board:**

| Feature | Linux | Windows | Where |
|---|---|---|---|
| Detect the board, read tilt in degrees | ✅ | 🚧 | `tools/` (Python), later `discgym` |
| Record raw data (CSV), replay recordings | ✅ | 🚧 | `tools/mft_probe.py`, `tools/mft_guided.py` |
| JSON output for scripts | ✅ | ❌ | `tools/analysis/` | analysis scripts (numpy/scipy), e.g. the [filter study](docs/architecture.md#filter-for-the-live-signal-study-2026-12-13) |
| `tools/system/` | `system-config.sh install / status / uninstall`: manages the system configuration (udev rule) |
| `tools/sensor/` |
| Live view (window) | ✅ | 🧪 | `discgym` (milestone M2); Linux tested on the board by hand, Windows builds but is untested |
| Recording with analysis | 🚧 | 🚧 | M3 |
| History chart / PDF | 🚧 | 🚧 | M4 |
| Joystick mode (virtual gamepad) | 🚧 | 🚧 | M5 |
| Tilt games | 🚧 | 🚧 | M6 |

✅ works · 🧪 implemented, untested on the board · 🚧 planned · ❌ not supported. Milestones: [`docs/roadmap.md`](docs/roadmap.md).

## The device

| | |
|---|---|
| Product | MFT Challenge Disc, older USB version (USB-B socket on the sensor housing under the platform) |
| USB ID | `17b5:0010`, "Lunatone MFT Sensor" |
| Interface | USB HID, vendor-defined, 64-byte reports at 30 Hz, no start command, no driver needed |
| Sensor | 2-axis accelerometer; tilt range about ±11° (mechanical stop) |

Details, evidence and conversion to degrees: [`docs/protocol.md`](docs/protocol.md).

## Quick start (Linux, on the machine the board is plugged into)

```bash
python3 tools/mft_probe.py                     # device, interfaces, driver, hidraw node
python3 tools/mft_probe.py --descriptor        # HID report descriptor
python3 tools/mft_probe.py --read 20 --csv recordings/my-tilt.csv
python3 tools/mft_guided.py --list             # guided recordings (protocol tests)
cargo run --release -p discgym                 # live view window (R recalibrates, Esc quits)
cargo run --release -p discgym -- --replay recordings/live-hand-20261213.csv   # without a board
```

Tilt the board **by hand** while testing software. Never stand on it for software tests.

**Access without sudo**, choose one:
- **Permanent:** `tools/system/system-config.sh install` installs the udev rule `70-mft-challenge-disc.rules` (access only to this board, for the logged-in user). `status` shows what is installed, `uninstall` removes it again. Same as `make system-install` / `system-status` / `system-uninstall`.
- **Temporary:** run `tools/sensor/grant-access.sh`. The access is gone after re-plugging the board.

**Without a board:** every tool can replay the recordings in `recordings/`, e.g. `python3 tools/mft_guided.py axes --replay recordings/tilt-hand.csv --fast`.

## Contents

| Path | |
|---|---|
| `tools/mft_probe.py` | find the device, decode the HID descriptor, read reports (stdlib only, read-only) |
| `tools/mft_guided.py` | guided, labelled recordings for protocol tests (stdlib only) |
| `tools/sensor/` | `sensor info/read/stream`: JSON output for scripts and sandboxed agents ([README](tools/sensor/README.md)) |
| `crates/` | Rust workspace: `discgym-core` (protocol, tilt, replay) and the `discgym` application (in development) |
| `tests/` | Python tests without hardware (`python3 -m pytest tests/`) |
| `Makefile` | build targets (`make` lists them); every target runs with nice level 10 |
| `scripts/check.sh` | runs all checks (Rust and Python), the same as CI |
| `recordings/` | raw recordings of the board, tilted by hand, used as test fixtures |
| `docs/` | [protocol](docs/protocol.md), [architecture](docs/architecture.md), [roadmap](docs/roadmap.md), [applications](docs/applications.md), [research](docs/research.md) |
| `70-mft-challenge-disc.rules` | udev rule for access without root |

## Safety

The manufacturer recommends:
- barefoot or in sports shoes (not in socks),
- on firm ground with free space around the board,
- slow movements, no jumping,
- observe the maximum load stated by the manufacturer.

## Contributing

See [`CONTRIBUTING.md`](CONTRIBUTING.md). In short: git-flow (`feature/*` → `develop`), English everywhere, code testable without hardware, `scripts/check.sh` must pass. Security issues: [`SECURITY.md`](SECURITY.md).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
