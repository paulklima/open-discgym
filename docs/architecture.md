# Architecture: language, structure, game engine

## Decision

**Rust**, as a Cargo workspace:

- a **core library** without GUI,
- **one application** for Windows and Linux built on **Bevy + bevy_egui**,
- a **report crate** for PDF/PNG reports (planned, M4).

The existing **Python tools** stay: as reference implementation and **test oracle** for the Rust code, and as small helpers (`tools/mft_probe.py`, `tools/mft_guided.py`).

## Requirements that drove the decision

- **Windows:** a single `.exe`, without installation, without Python, usable by non-technical Windows users.
- **Linux** as well, from the same code base.
- **2D and 3D games.**
- **GUI with charts** (menus, live view, recordings, history).
- **Local data**, no cloud.
- **Open source.**
- **AI-assisted development:** most code is written by a coding agent. A strict compiler that catches errors is an advantage; rewriting existing code and migrating APIs are cheap. What still costs human time: tests on real hardware, tests on Windows (VM or real PC), feedback.

## Alternatives considered

| Alternative | Strength | Why not |
|---|---|---|
| **Python core + Godot for games** (earlier proposal) | Python is strong for charts, PDF and numerics (scipy); replay tests already existed; 3D games in Godot via a local UDP stream | On Windows a PyInstaller bundle of about 60–150 MB, slow start, frequent antivirus false positives **[unverified]**. Two runtimes to ship. At 30 Hz Python is not a bottleneck, but distribution is. |
| **Reuse C/C++ from the Python world** | `hidapi` is a C library. The Python packages `hid`/`hidapi` are only wrappers around it, and numpy/scipy are C/Fortran. | No gain: the Rust crate `hidapi` compiles **the same C library**. The filters we need are a few dozen lines. scipy stays a **reference in tests**, not a runtime dependency. |
| **C++ with raylib + Dear ImGui** | mature, one `.exe`, easy to build with mingw | The compiler does not catch memory errors and undefined behaviour. For agent-written code the strict Rust compiler is an advantage. Build and dependencies (CMake, vcpkg) are more tedious than `cargo`. |
| **Go with Ebiten** | very easy cross-compile, one `.exe` | weak 3D, sparse GUI widgets, HID only via cgo, which removes the cross-compile advantage. |
| **Godot 4 (GDScript/C#)** | strongest 3D editor, export as `.exe` | HID needs a GDExtension in C++ or Rust, i.e. a second language anyway. Scenes are created in the editor and are hard for an agent to review. |
| **C#/.NET (Avalonia/MonoGame)** | good GUI, single-file publish | 30–70 MB `.exe`, HID via extra packages. No advantage over Rust. |
| **Web app with WebHID** (Chrome/Edge) | **no installation at all**, just open a page | Chromium browsers only (Firefox declines WebHID). Data lives in browser storage, is easily lost and awkward to back up. On Linux the udev rule is still needed. **Possible later as an add-on:** Bevy also runs as WebAssembly. |

**Result:** none of the alternatives is clearly stronger for *these* requirements.

**Why Bevy and not Godot (with a Rust extension):**
- Bevy is plain code. An agent can write and check it completely, also headless in tests.
- Godot relies on editor scenes. They are text files, but hard to review without seeing the editor.
- Godot has nicer 3D tooling. That only matters once 3D games are actually built; via the UDP stream Godot remains possible later.

**Why not egui alone:** enough for menus and charts, not for games. Bevy with egui covers both in **one** `.exe`.

**Points to watch with Rust:**

| Topic | Assessment |
|---|---|
| Board on Windows | HID class, no driver needed (according to the manufacturer). `hidapi` exists for Rust (`hidapi` crate). hidraw and udev do not apply on Windows. |
| Bevy API changes | **medium risk:** an agent migrates each version quickly. Remaining risk: extensions such as `bevy_egui` lag behind. Therefore pin versions and update deliberately. |
| Charts, PDF | somewhat more work, feasible: `plotters` (PNG/SVG), `egui_plot` live, PDF via `typst` as a library or `printpdf` **[unverified, check in spike]** |
| Numerics (zero-phase Butterworth, ellipse) | written in Rust, about 100–200 lines. **Python/scipy provides the reference values for the tests**; both implementations check each other. |
| Joystick | Linux: `evdev` crate (uinput). **Windows needs a virtual-controller driver** (vJoy, ViGEmBus or similar, admin installation) **[unverified]**. Which one is still to be decided (M5). |
| Latency | not a language question. Per report (every 33 ms) the computation takes microseconds. Delay comes from the report interval (up to 33 ms), the live filter (One-Euro: about 13 ms during movement, see "Filter for the live signal") and the display refresh (16 ms). |

**Sources:**
- [Bevy News](https://bevy.org/news/)
- [Godot (Wikipedia)](https://en.wikipedia.org/wiki/Godot_(game_engine))
- [gdext Releases](https://github.com/godot-rust/gdext/releases)
- [pygame-ce Releases](https://github.com/pygame-community/pygame-ce/releases)
- [evdev crate](https://docs.rs/evdev)
- [LSL FAQ](https://labstreaminglayer.readthedocs.io/info/faqs.html)
- [WebHID on Linux/udev](https://makishart.com/blog/2026/10/19/linux-udev-webhid-mouse-access/)
- [WebHID support](https://www.testmuai.com/learning-hub/webhid-browser-support/)

**Lab Streaming Layer** was considered for the live stream and is oversized for this use; UDP with JSON is enough.

## Architecture

```
open-discgym/               (Cargo workspace, open source)
├─ crates/discgym-core      library without GUI:
│                           source (hidraw | hidapi | replay | stdin) → degrees, zero point (rest + position check),
│                           One-Euro smoothing, shock flag, "no data" (implemented);
│                           edge contact / wobble detection, recordings (files),
│                           summary values (planned, M3/M4).
│                           Tested headless against recordings/*.csv
├─ crates/discgym           ONE application for Windows and Linux:
│                           Bevy + bevy_egui: live view and `discgym system` (implemented);
│                           games, recordings, history with charts, sound (planned)
├─ crates/discgym-report    (planned, M4) PDF/PNG report (typst or printpdf + plotters)
└─ (feature) joystick       (planned, M5) Linux uinput; Windows driver to be decided
tools/ (Python)             stays: mft_probe, mft_guided, reference computations
```

Data flow:

```
HID device | replay CSV ──► source              ← the ONLY place that reads the board
                              ▼
                            core                ← the ONLY place for: discard first report,
                              │                   degrees (asin), zero point (20 calm reports
                              │                   + position check), One-Euro (live), shock flag,
                              │                   "no data" > 0.5 s
      ┌───────────────┬───────┴────────┬──────────────────────┐
      ▼               ▼                ▼                      ▼
  live view      recording and     joystick            live stream (UDP 127.0.0.1,
  (M2, done)     analysis (M3,     (M5)                planned, no milestone yet)
                 zero-phase)                                  ▼
                      ▼                                external games
                  report (M4, PNG/PDF)
```

- **Only one process opens the board.** Otherwise there would be two zero points. If joystick and game run at the same time, one service distributes the values.
- **Measurements (M3)** are computed zero-phase on the raw values in degrees. Zero point and formula still come from the core library.
- **External games** receive finished values and do not recompute anything.

### Live stream, draft (not implemented)

**Status:** a design draft only; there is no UDP code yet and no milestone (see [`roadmap.md`](roadmap.md), "Later / ideas"). One JSON line per report, via UDP to `127.0.0.1`.

```json
{"v":1,"seq":1234,"t":12345.678,"raw":[402,191],"deg":[1.23,-0.45],"smooth":[1.10,-0.40],
 "zero":[-0.85,1.44],"status":"ok","shock":false}
```

| Key | Meaning |
|---|---|
| `v` | format version |
| `seq` | report sequence number |
| `t` | timestamp in seconds |
| `raw` | raw values [a, b] |
| `deg` | tilt in degrees [x, y] relative to the zero point, unfiltered |
| `smooth` | `deg` smoothed (One-Euro on the report times); holds its last value during a shock, (0, 0) if there is none yet |
| `zero` | zero point [x₀, y₀]: absolute tilt in degrees at rest, `null` until found |
| `status` | `ok` · `no_data` · `not_level` · `not_calibrated` |
| `shock` | shock: tilt beyond 15° on an axis relative to the zero point (absolute before a zero point exists), impossible for a board lying on the floor (pushes, taps, stepping off, lifting) |

- `deg` and `smooth` are **[x, y]** with **x = right positive** and **y = front positive**. Computed as absolute tilt (asin of the raw values) minus the zero point, see [`protocol.md`](protocol.md).

**Other boards (out of scope, YAGNI):** only the USB MFT Challenge Disc is supported. To keep the door open without building for it now, everything device-specific (finding the device, report layout, scaling to degrees, first-report quirk) stays inside the `source` and `core` boundary above, and the rest of the application only sees tilt in degrees with timestamps. No plugin system and no device abstraction beyond that until a second board is actually supported.

## Filter for the live signal (study, 2026-12-13)

The reference behaviour of the original software is an exponential moving average with weight ¼ (see [`protocol.md`](protocol.md)). We treated it as a starting point, not a requirement, and compared candidates on the recordings: [`tools/analysis/filter_study.py`](../tools/analysis/filter_study.py).

**Method:**
- All filters are causal (usable live) and work in degrees.
- **Matched noise:** every candidate is tuned to the same noise at rest as EMA ¼ (σ 0.021°, `drift`). Then we compare what that smoothing costs.
- **Delay and tracking RMS:** measured during hand movements (`axes`, `circle`, `stops`) against a zero-phase reference (Butterworth 4 Hz, forward-backward).
- **Step:** a synthetic 10° step.
- **Shock peak:** short spikes (≤ 3 reports above 1.5°) in `shock`, 7 events. That is a small sample.
- **Gain:** amplitude response for a 0.3° sine. It shows how much of the wobble band the filter removes.

| Filter | Noise at rest (deg) | Delay (ms) | Tracking RMS (deg) | Step rise 10-90 % (ms) | Overshoot (%) | Shock peak (deg) | Gain 3 / 6 / 9 Hz |
|---|---|---|---|---|---|---|---|
| raw (no filter) | 0.038 | 0 | 0.166 | 0 | 0.0 | 3.12 | 1.00 / 1.00 / 1.00 |
| EMA 1/4 (reference) | 0.021 | 82 | 0.374 | 267 | 0.0 | 1.44 | 0.42 / 0.24 / 0.18 |
| Butterworth 2nd, 1.6 Hz | 0.021 | 144 | 0.601 | 233 | 4.5 | 1.30 | 0.27 / 0.06 / 0.02 |
| One-Euro, min 1.06 Hz, beta 1 | 0.021 | 13 | 0.149 | 0 | 0.0 | 2.73 | 0.63 / 0.31 / 0.22 |
| Kalman CV, q 0.0103 | 0.021 | 84 | 0.517 | 233 | 18.9 | 1.40 | 0.27 / 0.14 / 0.10 |
| median-3 + EMA 1/4 | 0.022 | 113 | 0.503 | 267 | 0.0 | 1.33 | 0.42 / 0.17 / 0.20 |
| median-3 + One-Euro | 0.022 | 46 | 0.263 | 0 | 0.0 | 2.11 | 0.63 / 0.19 / 0.25 |
| median-5 + One-Euro | 0.023 | 79 | 0.407 | 0 | 0.0 | 1.66 | 0.40 / 0.00 / 0.16 |

![Filter study](img/filter-study.png)

**Result:**
- **One-Euro filter for the live view, games and joystick** (min cutoff ≈ 1 Hz, β ≈ 1 with speed in °/s).
  - At the same rest noise as EMA ¼ it is delayed **13 ms instead of 82 ms**, and its tracking error is **2.5× smaller**.
  - Fast movements pass almost unfiltered, and there is no overshoot.
- **Shocks are handled separately, not by the filter.**
  - One-Euro lets them through (2.7° instead of 1.4°).
  - A median in front only helps partly, because shocks last 2–3 reports, and it costs delay (median-5: 79 ms).
  - Instead, shock detection sets the `shock` flag, and the consumer decides, e.g. hold the last value in a game.
- **Rejected:**
  - Butterworth: more delay at the same noise, so the hypothesis did not hold.
  - Kalman with a constant-velocity model: 19 % overshoot, no advantage.
  - EMA ¼: kept only as a selectable "classic" option, if at all.
- **Measurements stay unfiltered or zero-phase:**
  - Wobble (3–12 Hz) and corrections are computed from the unfiltered or zero-phase filtered signal.
  - At 30 Hz the Nyquist limit is 15 Hz, and every live filter damps the wobble band (One-Euro 0.2–0.6).
- **Parameters in the code** (`crates/discgym-core/src/filter.rs`): min cutoff 1.06 Hz, β 1.0 with speed in °/s. They come from hand-tilted recordings. The live view ran with them on the board on Linux (host test 2026-12-13, [`testing.md`](testing.md)); whether they also suit games and the joystick is still open (hypothesis).

## Zero point and shocks (implemented in `discgym-core`)

- **Zero point:** 20 consecutive reports with a spread ≤ 0.3° per axis **and** a mean within ±5° of level. A still but tilted board (held at a stop, upright) gives the status `not_level` instead of a wrong zero point, which fixes the weakness of the vendor reference (`protocol.md`). `not_level` is held for one window (20 reports) after the last still-but-tilted window, then gives way to `not_calibrated` while the board moves. Tested on the recordings: found within the first rest phase in `axes`, `stops`, `circle`, `drift` and `shock`; never while the board is held at a stop.
- **Shock:** tilt beyond 15° on an axis, relative to the zero point once one exists (absolute before), so a floor tilted up to 5° does not move the stops towards the threshold (recordings replayed with a simulated floor tilt of ±4° and ±5°: 0 false shocks instead of up to 581 frames, real shocks still flagged). **Hypothesis**, with a known failure mode: if the zero point is found while the board is held still but tilted on a level floor (e.g. −4.5°), the opposite stop (+12.5°) reads 17° and is flagged on every hit. Accepted, because a false shock at a stop only holds `smooth` near the stop, while a missed real shock lets a spike into `smooth`; checking absolute and relative tilt together misses real shocks on a tilted floor. Planned board test: calibrate while holding the board about 4° tilted on a level floor, then hit the opposite stop. The mechanical stops are at about ±11–12.5°, so 15° cannot be a real tilt of a board lying on the floor. Hitting a stop by hand briefly reads above the stop: in `recordings/live-hand-20261213.csv` 29 reports lie between 12.5° and 15° absolute, up to 14.9° (runs of 1–7 reports, see [`protocol.md`](protocol.md), Characteristics). These are below the shock threshold and not flagged; the replay summary leaves out readings above 13.5° and says how many, and summary values (M3) must do the same. During a shock the smoothed value holds its last value. Measured on the recordings: hitting a stop by hand gives jumps of up to 5.6° per report and taps 3–7°, so the size of a jump cannot separate the two. Taps below 15° (live test: up to 4.8°) are therefore not flagged (**hypothesis:** harmless for live use because they last only 1–3 reports).
- **No data:** no report for more than 0.5 s.
- **Smoothing on report times:** the One-Euro filter counts report periods from the timestamps (normal jitter = 1 period, a dropped report = 2), so at a steady 30 Hz it is the plain filter. It starts fresh after a gap in the reports longer than 0.5 s and on the first calm report after a shock longer than 0.5 s. The times are receive times: a report delivered late and followed by a burst counts one period too many (small, short overshoot). During a shock `smooth` holds its last value; without one (first frame, after recalibrating or a gap) it is (0, 0) and the shock does not enter the filter.
- **Parameters:** invalid values are replaced by defaults (the zero window is capped at 900 reports); `Pipeline::param_corrections` lists what was corrected.

## Source layer (implemented in `discgym-core`)

`discgym_core::source` reads reports in a background thread and sends events through a channel: `Connected(description)`, `Report { data, time_s }`, `Disconnected(reason)`. `time_s` is on one monotonic clock per source, the same one `SourceHandle::now_s` reads, so it fits `Pipeline::push` and `Pipeline::status_at`. Dropping the handle stops the thread.

- **Board (`spawn_hid`, cargo feature `hid`, on by default):**
  - Linux: finds the hidraw node in sysfs (`HID_ID` of `17b5:0010`) and opens it **read-only** with std, so the read-only ACL of `tools/sensor/grant-access.sh` is enough (hidapi would open read-write). Reads wait with `poll` and a 200 ms timeout (`rustix`), so a silent board cannot block the thread and a dropped handle stops it within 200 ms; an interrupted read (`EINTR`) is retried, not treated as a lost board. Windows: hidapi with its native backend (200 ms read timeout).
  - Never writes to the device.
  - **Reconnect:** if the board is missing, cannot be opened or disappears, the source sends `Disconnected` and retries every 1 s; after re-plugging it sends `Connected` again. `Disconnected` is repeated only when the reason changes, not on every retry; after every `Connected` the next loss is reported again, even with the same reason. A permission error names `discgym system install` (udev rule) and, as the temporary alternative, `grant-access.sh`; the window then points to its "System" section. The ACL of `grant-access.sh` is lost on re-plug, so it must be run again.
  - **Every `Connected` needs a new `Pipeline`:** the first report after opening is stale and only a fresh pipeline discards it (zero point is searched again).
- **Recording (`spawn_replay`):** real-time pace from the recorded times, optionally looped; a loop skips the recording's stale first report. Times that are not finite or go backwards send only `Disconnected` with the reason (no `Connected`); `replay::parse_csv` already rejects such files.
- **stdin (`spawn_stdin`):** JSON lines of `sensor stream --raw`, for a sandbox without USB access. Lines without a report, lines that are not UTF-8 and lines over 64 KiB are skipped; a read error ends the source with `Disconnected` and the error. Single-use: the thread holds stdin while it waits, so start at most one stdin source per process.
- The HID path is tested with a fake device (reconnect logic) and a fake sysfs tree. On Linux it read the board in the host test of 2026-12-13 ([`testing.md`](testing.md)). Reconnect after re-plugging on the real board and the Windows path are still to be checked by hand (**hypothesis** until then).

## Live view (implemented in `discgym`, M2)

`discgym` without arguments opens the live view window for the board; `discgym --replay <csv>` plays a recording in a loop (explicit forms: `discgym live --window [--replay <csv>]`). The text modes (`live`, `live --replay`, `live --stdin`, `replay`) stay.

- **Stack:** Bevy 0.20 + bevy_egui 0.43, drawn with the egui painter. Bevy runs with `default-features = false` and only what a window with egui needs (`bevy_winit`, `bevy_window`, `bevy_render`, `bevy_core_pipeline`, `bevy_log`, `keyboard`, `mouse`, `std`, `multi_threaded`, `x11`, `wayland`): no audio, 3D, gamepad, Bevy UI or text. bevy_egui without clipboard, URL opening and picking, but with egui's bundled fonts.
- **Data flow:** a Bevy system drains the source channel with `try_recv` once per frame (never blocks) and feeds `LiveState` (`crates/discgym/src/live_state.rs`): a **new `Pipeline` on every `Connected`**, `status_at(now)` every frame for "no data", shock count, a 2 s trace and the measured report rate. The window keeps updating without focus (`WinitSettings::continuous`), because the board, not the keyboard, is the input.
- **Display:** target for ±12° with rings every 3°, a level zone (1.5°, display only, not a norm), an edge ring at 11° for the mechanical stop (lights up when the dot reaches it; radial, **hypothesis**), the dot at `smooth` (x right, front tilt **up** on screen), a fading trace of the last 2 s. If the status is not `ok`, the dot is greyed and holds its position and a large message says why (no data with the disconnect reason, calibrating, not level). A shock shows a red ring for 0.5 s; the dot holds because the pipeline holds `smooth`.
- **Side panel:** source, status, `deg` and `smooth`, zero point, shock count, report rate, "Recalibrate" (also key R), Esc quits, and the safety line "Have something to hold on to. Not a medical device."
- **Tests:** the pure logic (tilt → screen, trace, rate, status texts, `LiveState` incl. reconnect and a replay of `recordings/live-hand-20261213.csv`) is unit-tested headless. The window itself is checked by hand only: tested on the board by hand on Linux (2026-12-13, [`testing.md`](testing.md)); **untested on Windows**.
- **Linux libraries:** winit's `wayland-dlopen` is on, so libwayland is loaded at run time: the build needs no `libwayland-dev`, and the binary links only libc/libm/libgcc_s (X11 and xkbcommon are loaded at run time anyway).
- **No display:** on Linux without `WAYLAND_DISPLAY`/`DISPLAY` the program says so and points to the text view instead of panicking.
- **Size:** release binaries are fully stripped (`strip = true`): Linux about 43 MB (62 MB with symbols), Windows `.exe` (gnu, local build) about 37 MB. Further options (`lto = "fat"`, `opt-level = "s"`) were measured but not adopted (see the workspace `Cargo.toml`).
- **GPU:** Bevy renders through wgpu with only the Vulkan and DirectX 12 backends enabled (no OpenGL fallback): Linux needs a working Vulkan driver, Windows DirectX 12 or Vulkan. VMs and old machines may fail at start; `discgym live` (text view) is the fallback.

## System integration (implemented in `discgym`, Linux)

Release users only get the binary, so the system files open-discgym needs are embedded in it and installed by the program itself: `discgym system status | install [--dry-run] | uninstall [--dry-run]`, and the same in the "System" section of the live view window. Other systems print that nothing is needed (HID needs no driver).

- **Items** (`crates/discgym/src/system.rs`, `ITEMS`): name, target path, embedded content, earlier published versions, legacy paths, hook. Today one item: the udev rule `70-mft-challenge-disc.rules` (`include_str!` of the repository file, the single source) at `/etc/udev/rules.d/`, hook `udevadm control --reload-rules`, then `udevadm trigger --action=change` only for the board's hidraw node(s) and its USB device (`--subsystem-match=usb --attr-match=idVendor=17b5 --attr-match=idProduct=0010`), then `udevadm settle --timeout=10`; usually no re-plug is needed. Device paths as `udevadm trigger` arguments need systemd ≥ 233 (Debian 12: 252, Ubuntu 22.04: 249); **not yet tested on a host with the board**.
- **Migration and ownership:** installed files start with a "Managed by open-discgym" line. A file at a target path is ours if it starts with that line or equals a known earlier published version; anything else (a hand-written rule, a directory, a symlink) is left alone: `install` and `uninstall` refuse and say why. `status` reports per item not installed / up to date / outdated / not ours / legacy file present, plus whether the board node exists and is readable; it exits 1 if something needs action. If the rule is up to date but the board is not readable, it says to re-plug the board or log in again instead of recommending `install`.
- **Privileges:** the window never runs as root. Install and uninstall build one shell script that runs as root: it first sets a fixed `PATH` (system directories only), `IFS`, `LC_ALL` and `umask`, carries the file content itself in a quoted here-document (root reads no user-writable file), re-checks ownership, writes a temp file next to the target and moves it over the target (atomic). The CLI runs it with `sudo env -i /bin/sh -c` (or `env -i /bin/sh -c` with a cleared environment when already root), the window with `pkexec env -i /bin/sh -c` in a background thread after a confirmation dialog that shows the whole script (the root shell starts with an empty environment); the plan is built again before running and runs only if unchanged. `sudo`/`pkexec` are taken only from `/usr/bin`, `/bin` or `/usr/sbin`; without `pkexec` the window shows the terminal command. `--dry-run` prints the script and changes nothing. Script exit codes: 3 failed step (named), 4 refused, 5 files changed but udev hook failed; pkexec 126 (dismissed) and 127 (not authorised) are reported separately.
- **Tests:** status, install, outdated → update, earlier versions, foreign files/directories/symlinks refused, ownership re-check in the script, legacy removal, uninstall, dry run, here-document quoting, hostile `PATH`, failure keeps the previous rule, exit codes (fake `pkexec`), narrow hook (fake `udevadm`) run against a temp root without root rights. Not tested in the sandbox: the real `/etc`, `sudo`, `pkexec`, udev and the board. **Host test** (Linux, 2026-12-13, [`testing.md`](testing.md)): the reworked version (fixed `PATH`, empty environment, ownership check, narrow trigger) installs and removes the rule from the console (sudo) and the window (pkexec); after re-plugging, the board is readable without `grant-access.sh`.

## Spike

| # | Item | Status (2026-12-13) |
|---|---|---|
| 1 | A Rust core reads the replays and computes degrees, zero point and metrics; the values match the Python reference (degrees at the confirmed points; in `stops` the zero point is **not** set while tilted) | done for degrees and zero point; metrics come with M3 |
| 2 | A Windows `.exe` is **built on Linux** (cross-build with mingw-w64, or via CI); smoke test under Wine, then a test in a Windows VM or PC with a real board | built (local gnu cross-build, CI msvc); not tested on the board |
| 3 | Bevy with bevy_egui shows a live dot, a menu and a chart | live dot done (live view); menu and chart open |
| 4 | A PDF report with a chart is produced | open (M4) |
| 5 | Linux: joystick via uinput in Neverball, board tilted by hand | open (M5) |

## Engineering standards

Every check runs locally with `scripts/check.sh` and in CI (`.github/workflows/ci.yml`).

| Area | Rust | Python tools |
|---|---|---|
| Toolchain | `rust-toolchain.toml` pins the toolchain (same version as the casket feature); MSRV = pinned version (`rust-version`); `Cargo.lock` committed, `--locked` everywhere | Python ≥ 3.11, standard library only (numpy/scipy only in analysis scripts and test oracles) |
| Formatting | `cargo fmt --check` (`rustfmt.toml`) | `ruff format --check` (`ruff.toml`) |
| Linting | `cargo clippy --all-targets --all-features -- -D warnings`; workspace `[lints]`: `unsafe_code = "forbid"`, `missing_docs`, clippy pedantic | `ruff check` |
| Tests | unit tests, `proptest` for the numerics, integration tests replaying `recordings/` against golden values from the Python reference (`crates/discgym-core/tests/data/make_golden.py`); coverage with `cargo llvm-cov` in CI | `pytest` |
| Dependencies | `cargo deny check` (`deny.toml`): permissive licence allow-list, RustSec advisories, yanked crates, wildcards, allowed sources | none at runtime |
| SBOM | CycloneDX per release (`cargo cyclonedx`), attached to the release | – |
| Third-party licences | `cargo about` (`about.toml`, `about.hbs`) → `THIRD_PARTY_LICENSES.txt` attached to every release | – |
| Licensing metadata | `license = "MIT OR Apache-2.0"` in every crate; SPDX header in source files. Full REUSE compliance is not planned (it would duplicate the licence files). | same |
| Releases | git-flow `release/x.y.z`, tag `vX.Y.Z` → `.github/workflows/release.yml`: Linux and Windows binaries (Windows with static CRT), SBOM, licences, `SHA256SUMS`, **draft** release. Signing of checksums **[to decide]** | – |
| CI | Linux and Windows; actions pinned to commit SHAs; minimal permissions | ruff + pytest on 3.11 and 3.14 |
| Hygiene | `.editorconfig`, `scripts/check.sh`, Dependabot (cargo, GitHub Actions) against `develop` | same |
| Community files | `CONTRIBUTING.md`, `SECURITY.md` (private vulnerability reporting), `CHANGELOG.md`, issue and PR templates. `CODE_OF_CONDUCT.md` **[to decide: needs a contact]** | – |

**In the dev sandbox:** `cargo-deny`, `cargo-about`, `cargo-cyclonedx` and `ruff` are casket project features (`.casket/features/*`: official release binaries, checksum-verified, version pinned in `.casket/config.toml`). `cargo llvm-cov` runs only in CI (it needs the LLVM tools, which the Rust feature leaves out to stay small).

**On a host without the tools:** `make` falls back to the build container `container/Containerfile` (Debian 12, same pinned versions, same checksum-verified downloads; run by `scripts/in-container.sh` with podman or docker). Release binaries are built in the same container (`make dist` locally, the release workflow on GitHub), and `scripts/verify-dist.sh` checks that the Linux binary needs at most glibc 2.35 (the limit in `scripts/versions.sh`; Debian 12 itself ships 2.36).

## Tools and access

- **Dev sandbox:** development runs in a casket sandbox. Rust comes as the casket project feature `.casket/features/rust/` (rustc, cargo, clippy, rustfmt, standard library for `x86_64-pc-windows-gnu`; official packages, sha256-verified, without rustup). The version is pinned in `.casket/config.toml` under `[features.pin.rust]`. Only what cannot be moved into the feature goes into `Casket.Containerfile`: mingw-w64 (linker for Windows) and the `-dev` headers for hidapi and Bevy. Every change to the feature, the Containerfile or the project config must be approved on the host at the next start.
- **Board from the sandbox:** the sandbox sees no USB devices. The read-only tool `tools/sensor/` runs on the host and is exposed to the sandbox via casket machine exec (see [`tools/sensor/README.md`](../tools/sensor/README.md); access setup with `tools/sensor/grant-access.sh`). This allows measurements from the sandbox while the board is tilted by hand.

## Open points

1. **SmartScreen:** unsigned `.exe` files show "Windows protected your PC". Users then have to choose "More info → Run anyway", or the file is signed. Signing costs money; cost and procedure are **[unverified]**.
2. **PDF generation** in Rust (`typst` vs. `printpdf`) **[unverified, check in spike]**.
3. **Joystick on Windows** needs a virtual-controller driver **[unverified]**; choose one for M5 (maintenance status, licence, installation).
4. **WebAssembly build** of the app as a no-install alternative: possible later.
5. **Bevy and the GPU requirement:** Bevy (chosen for the games, M6) costs a large binary and needs a GPU driver for what is today a 2D egui view. Revisit only if start failures on users' machines are reported.
