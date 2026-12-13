# Testing

Automated tests run without the board: they replay the recordings in `recordings/` (see [`CONTRIBUTING.md`](../CONTRIBUTING.md)). A replay is not the board. What can only be checked on a real host or with the real board is recorded here.

**Rule:** a feature that needs the board, a window or the host system is marked ✅ ("works") in the README only with an entry in this log for that platform. Without one it stays 🧪. Features without hardware (e.g. replaying a recording) count as host-tested on Linux through the automated tests; on Windows they stay 🧪 until someone runs them by hand. When the code behind an entry changes substantially, the entry no longer covers it until the test is repeated.

The board is always tilted **by hand** for these tests. Nobody stands on it.

## Host test log

| Date | Version / commit | Platform | What was tested | Board or replay | Result |
|---|---|---|---|---|---|
| 2026-12-11 | `develop` | Linux (x86_64) | Python tools: reading and recording with `tools/mft_probe.py` and `tools/mft_guided.py` | board, tilted by hand (maintainer) | works; the recordings are in `recordings/` (`tilt*.csv`, `*-20261211-*`) |
| 2026-12-13 | `develop` | Linux (x86_64) | `tools/sensor/` JSON output (`sensor stream --raw`), recorded as `recordings/live-hand-20261213.csv` | board, tilted by hand (maintainer) | works |
| 2026-12-13 | `develop`, before v0.1.0 | Linux (x86_64) | Live view window (`discgym`) | board, tilted by hand (maintainer) | works |
| 2026-12-13 | `develop`, before v0.1.0 (implementation before the security rework) | Linux (x86_64) | `discgym system install` and `uninstall`, from the window ("System" section, pkexec) and from the console (sudo) | host system (maintainer) | works; the reworked version is not covered and needs a new test |
| 2026-12-13 | `develop`, before v0.1.0 | Linux (x86_64) | Release dry run: archives from `make fresh` (`dist/`) | host, no board needed (maintainer) | works |

**Not tested yet:** Windows on the board (any feature); the archives built by the release workflow (Linux in the Debian 12 build container, `x86_64-pc-windows-msvc`); reconnect after re-plugging the board; the reworked `discgym system install`.
