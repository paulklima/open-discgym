# open-discgym

**Free, open software for the USB version of the MFT Challenge Disc** balance board (sensor `17b5:0010`, "Lunatone MFT Sensor"), for Linux and Windows:

- **live view** of the board's tilt,
- **recording** with open raw data (CSV) and **analysis** (personal trend values),
- **tilt games**,
- **joystick mode:** use the board as a gamepad in other games.

All local, no account, no cloud.

> **Status: preview (0.1.0).** The USB protocol is understood and documented ([`docs/protocol.md`](docs/protocol.md)). The program `discgym` has a live view (window and text), tested on the board on Linux, and sets up access to the board on Linux (being reworked; to be host-tested again). **Not in 0.1.0 yet:** recording with analysis (M3), history (M4), joystick mode (M5) and games (M6), see [`docs/roadmap.md`](docs/roadmap.md). Windows builds are **experimental and untested** on the board. What was tested where: [`docs/testing.md`](docs/testing.md).

## Looking for software for the MFT Challenge Disc USB?

The official software and documentation are available from the manufacturer's [support page](https://www.mft-bodyteamwork.com/en/support). open-discgym is an independent alternative for the **older USB board**: open source, runs on Linux as well as Windows, keeps all data in plain files and will add a joystick mode.

It does **not** offer exercise programmes, and it is **not** meant to replace the manufacturer's current Bluetooth boards or mobile apps.

> **Not a medical device.** This is training and fitness software. All values are personal trend values, not norms and not diagnoses. What, how long and on which leg someone trains is decided by a physiotherapist or coach, not by this software.
>
> Not affiliated with, endorsed by or supported by the manufacturer. "MFT" and "Challenge Disc" are used only to describe compatibility.

## Supported hardware

| Hardware | Connection | Linux | Windows | Notes |
|---|---|---|---|---|
| **MFT Challenge Disc, USB version** (`17b5:0010`, "Lunatone MFT Sensor") | USB cable | ✅ supported | 🧪 experimental | the board this project is for |
| MFT Challenge Disc 2.0 / Digital | Bluetooth | ❌ | ❌ | out of scope, use the manufacturer's app |
| Other MFT discs with a Bluetooth sensor (e.g. Fit Disc 2.0) | Bluetooth | ❌ | ❌ | out of scope |
| MFT discs without a sensor | – | – | – | nothing to read |
| Boards from other manufacturers | – | ❌ | ❌ | out of scope for now |

**Features for the USB board:**

| Feature | Linux | Windows | Where |
|---|---|---|---|
| Detect the board, read tilt in degrees | ✅ | 🧪 | `discgym`, `tools/` (Python) |
| Access to the board without root | 🧪 | not needed | `discgym system install` or the "System" section of the window; the previous version was host-tested, the reworked one in 0.1.0 is pending a host test |
| Record raw data (CSV) | ✅ | ❌ | `tools/mft_probe.py`, `tools/mft_guided.py` (Linux only) |
| Replay recordings | ✅ | 🧪 | `discgym replay`, `discgym --replay`; the Python tools with `--replay` |
| JSON output for scripts | ✅ | ❌ | `tools/sensor/` |
| Live view (window) | ✅ | 🧪 | `discgym` (milestone M2); Linux tested on the board by hand, Windows builds but is untested |
| Recording with analysis | 🚧 | 🚧 | M3 |
| History chart / PDF | 🚧 | 🚧 | M4 |
| Joystick mode (virtual gamepad) | 🚧 | 🚧 | M5 |
| Tilt games | 🚧 | 🚧 | M6 |

✅ works (see the [rule and host test log](docs/testing.md)) · 🧪 implemented, not yet host-tested on this platform · 🚧 planned · ❌ not supported. Milestones: [`docs/roadmap.md`](docs/roadmap.md).

## The device

| | |
|---|---|
| Product | MFT Challenge Disc, older USB version (USB-B socket on the sensor housing under the platform) |
| USB ID | `17b5:0010`, "Lunatone MFT Sensor" |
| Interface | USB HID, vendor-defined, 64-byte reports at 30 Hz, no start command, no driver needed |
| Sensor | 2-axis accelerometer; tilt range about ±11° (mechanical stop) |

Details, evidence and conversion to degrees: [`docs/protocol.md`](docs/protocol.md).

## Requirements

- **x86_64** PC with Linux or Windows (Windows: experimental).
- **Linux:** glibc ≥ 2.35 (e.g. Debian 12, Ubuntu 22.04 or newer); Wayland or X11. The release binary is built in a Debian 12 container, and the release workflow checks this glibc floor before the release is created.
- **Graphics:** a GPU with a working **Vulkan** driver (Linux) or **DirectX 12 or Vulkan** (Windows). There is no OpenGL fallback, so virtual machines and old computers may fail to open the window. The text view `discgym live` works without a GPU.
- The board: MFT Challenge Disc, USB version (`17b5:0010`).

## Getting started (release download)

1. Download the archive for your system from [GitHub Releases](https://github.com/paulklima/open-discgym/releases), together with `SHA256SUMS`:
   - Linux: `discgym-v0.1.0-x86_64-unknown-linux-gnu.tar.gz`
   - Windows (**experimental, untested on the board**): `discgym-v0.1.0-x86_64-pc-windows-msvc.zip`
2. Verify the download (in the download folder): `sha256sum --ignore-missing -c SHA256SUMS` (Linux) or `Get-FileHash <archive>` in PowerShell and compare with the line in `SHA256SUMS` (Windows).
3. Extract it and change into the folder: `tar -xzf discgym-v0.1.0-x86_64-unknown-linux-gnu.tar.gz && cd discgym-v0.1.0-x86_64-unknown-linux-gnu` (Linux), or "Extract all" (Windows, then run `discgym.exe` from that folder).
4. **Linux, once:** let your user read the board without root:
   ```bash
   ./discgym system install     # installs a udev rule, asks for your sudo password; usually no re-plug needed
   ./discgym system status      # check: "up to date" and "readable by <you>"
   ```
   It prints every command before running it (`--dry-run` only prints). `./discgym system uninstall` removes the rule again. The live view window can do the same in its "System" section (password dialog via `pkexec`).
   This was host-tested in its previous version; the reworked version in 0.1.0 still needs a host test (🧪, see [`docs/testing.md`](docs/testing.md)). The temporary alternative without a permanent rule is `tools/sensor/grant-access.sh` from the source tree.
   **Windows:** nothing to set up, the board needs no driver. The `.exe` is not signed, so Windows SmartScreen may show "Windows protected your PC": choose "More info" → "Run anyway" only if the checksum from step 2 matched.
5. Start it:
   ```bash
   ./discgym                         # live view window (R recalibrates, Esc quits)
   ./discgym live                    # text view in the terminal (Ctrl+C ends)
   ./discgym --replay recording.csv  # window for a recording, without a board (the archive has no recordings;
                                     # e.g. take one from recordings/ in the repository)
   ./discgym --help                  # all commands
   ```

0.1.0 is a **preview**: it shows the board live. Recording with analysis (M3), history (M4), joystick mode (M5) and games (M6) come later.

## Problems?

- Bugs and questions: [GitHub issues](https://github.com/paulklima/open-discgym/issues). Please leave out personal or health details.
- Security issues: privately, see [`SECURITY.md`](SECURITY.md); not as a public issue.
- If the window does not open, try the text view `discgym live` and include the error message and your graphics setup in the issue.

## Quick start for developers (Linux, from the source tree)

```bash
python3 tools/mft_probe.py                     # device, interfaces, driver, hidraw node
python3 tools/mft_probe.py --descriptor        # HID report descriptor
python3 tools/mft_probe.py --read 20 --csv recordings/my-tilt.csv
python3 tools/mft_guided.py --list             # guided recordings (protocol tests)
cargo run --release -p discgym                 # live view window (R recalibrates, Esc quits)
cargo run --release -p discgym -- --replay recordings/live-hand-20261213.csv   # without a board
make                                           # list of build targets (checks, release, dist)
```

**Only podman or docker installed?** `make` then runs every target in the build container (`container/Containerfile`: Rust, Windows cross linker, cargo-deny/about/cyclonedx, ruff, Python, all versions pinned). The first run builds the image; `make release` leaves the binary in `target/release/discgym`, `make dist` builds and verifies release archives in `dist/` (the release workflow builds its Linux binary in the same container). `make all` builds and checks everything, `make fresh` starts from zero (`make distclean` removes build output, images and caches).

Tilt the board **by hand** while testing software. Never stand on it for software tests.

**Access without sudo**, choose one:
- **Permanent:** `cargo run --release -p discgym -- system install` installs the udev rule `70-mft-challenge-disc.rules` (embedded in the binary; access only to this board, for the logged-in user). `system status` shows what is installed and whether the board is readable, `system uninstall` removes it again.
- **Temporary:** run `tools/sensor/grant-access.sh`. The access is gone after re-plugging the board.

**Without a board:** every tool can replay the recordings in `recordings/`, e.g. `python3 tools/mft_guided.py axes --replay recordings/tilt-hand.csv --fast`.

## Contents

| Path | |
|---|---|
| `tools/mft_probe.py` | find the device, decode the HID descriptor, read reports (stdlib only, read-only) |
| `tools/mft_guided.py` | guided, labelled recordings for protocol tests (stdlib only) |
| `tools/sensor/` | `sensor info/read/stream`: JSON output for scripts and sandboxed agents ([README](tools/sensor/README.md)) |
| `tools/analysis/` | analysis scripts (numpy/scipy), e.g. the [filter study](docs/architecture.md#filter-for-the-live-signal-study-2026-12-13) |
| `crates/` | Rust workspace: `discgym-core` (protocol, tilt, sources) and the `discgym` application (live view, `discgym system`) |
| `tests/` | Python tests without hardware (`python3 -m pytest tests/`) |
| `Makefile` | build targets (`make` lists them); every target runs with nice level 10 |
| `scripts/check.sh` | runs all checks (Rust and Python), the same as CI |
| `recordings/` | raw recordings of the board, tilted by hand, used as test fixtures |
| `docs/` | [protocol](docs/protocol.md), [architecture](docs/architecture.md), [roadmap](docs/roadmap.md), [applications](docs/applications.md), [research](docs/research.md), [testing](docs/testing.md) |
| `70-mft-challenge-disc.rules` | udev rule for access without root; embedded in `discgym` and installed by `discgym system install` |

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
