# Architecture: language, structure, game engine

## Decision

**Rust**, as a Cargo workspace:

- a **core library** without GUI,
- **one application** for Windows and Linux built on **Bevy + bevy_egui**,
- a **report crate** for PDF/PNG reports.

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
| Latency | not a language question. Per report (every 33 ms) the computation takes microseconds. Delay comes from the report interval (up to 33 ms), the ¼ low-pass (time constant about 120 ms) and the display refresh (16 ms). |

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
│                           HID (hidapi) | replay CSV → degrees, zero point (rest + position check),
│                           low-pass, shock / edge contact / wobble detection, "no data";
│                           recordings (files), summary values.
│                           Tested headless against recordings/*.csv
├─ crates/discgym           ONE application for Windows and Linux:
│                           Bevy (2D/3D games) + bevy_egui (menus, live view,
│                           recordings, history with charts), sound
├─ crates/discgym-report    PDF/PNG report (typst or printpdf + plotters)
└─ (feature) joystick       Linux uinput; Windows driver to be decided
tools/ (Python)             stays: mft_probe, mft_guided, reference computations
```

Data flow:

```
HID device | replay CSV ──► source              ← the ONLY place that reads the board
                              ▼
                            core                ← the ONLY place for: discard first report,
                              │                   degrees (asin), zero point (20 calm reports
                              │                   + position check), ¼ low-pass, shock flag,
                              │                   "no data" > 0.5 s
      ┌───────────────┬───────┴────────┬──────────────────────┐
      ▼               ▼                ▼                      ▼
  live view      recording and     joystick            live stream (UDP 127.0.0.1)
  (M2)           analysis (M3,     (M5)                       ▼
                 zero-phase)
                      ▼                                external games
                  report (M4, PNG/PDF)
```

- **Only one process opens the board.** Otherwise there would be two zero points. If joystick and game run at the same time, one service distributes the values.
- **Measurements (M3)** are computed zero-phase on the raw values in degrees. Zero point and formula still come from the core library.
- **External games** receive finished values and do not recompute anything.

### Live stream, version 1

One JSON line per report, via UDP to `127.0.0.1`.

```json
{"v":1,"seq":1234,"t":12345.678,"raw":[402,191],"deg":[1.23,-0.45],"smooth":[1.10,-0.40],
 "zero":[284.5,209.0],"status":"ok","shock":false}
```

| Key | Meaning |
|---|---|
| `v` | format version |
| `seq` | report sequence number |
| `t` | timestamp in seconds |
| `raw` | raw values [a, b] |
| `deg` | tilt in degrees [x, y], unfiltered |
| `smooth` | tilt in degrees [x, y], smoothed |
| `zero` | zero point [a₀, b₀] in raw values |
| `status` | `ok` · `no_data` · `not_level` · `not_calibrated` |
| `shock` | shock detected |

- `deg` and `smooth` are **[x, y]** with **x = right positive** and **y = front positive**. On the board that is x = −(b − b₀) and y = +(a − a₀), see [`protocol.md`](protocol.md).

**Other boards (out of scope, YAGNI):** only the USB MFT Challenge Disc is supported. To keep the door open without building for it now, everything device-specific (finding the device, report layout, scaling to degrees, first-report quirk) stays inside the `source` and `core` boundary above, and the rest of the application only sees tilt in degrees with timestamps. No plugin system and no device abstraction beyond that until a second board is actually supported.

## Comparing filters instead of adopting one

The reference behaviour of the original software is an exponential moving average with weight ¼ (see [`protocol.md`](protocol.md)). That is a **starting point, not a requirement.** In the spike the candidates are compared on the recordings in `recordings/`:

| Candidate | Idea |
|---|---|
| EMA ¼ | reference behaviour |
| 2nd-order Butterworth, low-pass ~4–6 Hz, causal | flat passband, less delay for the same smoothing (hypothesis, to check) |
| One-Euro filter | smooths strongly at rest, little delay on fast movement; intended for the live view and games |
| Kalman (position + velocity) | delivers velocity as well (for corrections and wobble) |
| Median-3 before smoothing | removes shocks (single outliers) |

**Criteria:**
- noise at rest (σ)
- delay and overshoot on steps (`stops`, `upright`)
- suppression of shocks (`shock`)
- computational cost, which is negligible here

**Evaluation:** as table and chart, with Python/scipy as reference.

**Principle:** the **live view** may smooth, the **measurements** may not smooth arbitrarily.
- Wobble (3–12 Hz) and corrections are computed from the **unfiltered** or zero-phase filtered signal.
- At 30 Hz the Nyquist limit is 15 Hz. A live filter at ~5 Hz would smooth the wobble away.

## Spike

1. A Rust core reads the replays and computes degrees, zero point and metrics. The values match the Python reference.
   - degrees at the confirmed points,
   - in `stops` the zero point is **not** set while tilted.
2. A Windows `.exe` is **built on Linux**, either as a cross-build with mingw-w64 or later via CI.
   - First smoke test under Wine (HID probably does not work there).
   - Then a test in a Windows VM with a real board.
3. Bevy with bevy_egui shows a live dot, a menu and a chart.
4. A PDF report with a chart is produced.
5. Linux: joystick via uinput in Neverball, board tilted by hand.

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

## Tools and access

- **Dev sandbox:** development runs in a casket sandbox. Rust comes as the casket project feature `.casket/features/rust/` (rustc, cargo, clippy, rustfmt, standard library for `x86_64-pc-windows-gnu`; official packages, sha256-verified, without rustup). The version is pinned in `.casket/config.toml` under `[features.pin.rust]`. Only what cannot be moved into the feature goes into `Casket.Containerfile`: mingw-w64 (linker for Windows) and the `-dev` headers for hidapi and Bevy. Every change to the feature, the Containerfile or the project config must be approved on the host at the next start.
- **Board from the sandbox:** the sandbox sees no USB devices. The read-only tool `tools/sensor/` runs on the host and is exposed to the sandbox via casket machine exec (see [`tools/sensor/README.md`](../tools/sensor/README.md); access setup with `tools/sensor/grant-access.sh`). This allows measurements from the sandbox while the board is tilted by hand.

## Open points

1. **SmartScreen:** unsigned `.exe` files show "Windows protected your PC". Users then have to choose "More info → Run anyway", or the file is signed. Signing costs money; cost and procedure are **[unverified]**.
2. **PDF generation** in Rust (`typst` vs. `printpdf`) **[unverified, check in spike]**.
3. **Joystick on Windows** needs a virtual-controller driver **[unverified]**; choose one for M5 (maintenance status, licence, installation).
4. **WebAssembly build** of the app as a no-install alternative: possible later.
