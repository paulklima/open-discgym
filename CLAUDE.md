# CLAUDE.md: open-discgym

Open-source software for the **USB version of the MFT Challenge Disc** balance board (sensor `17b5:0010`, "Lunatone MFT Sensor") on Linux and Windows: live view, recording with analysis, tilt games, joystick. No exercise programmes; not a replacement for the vendor's Bluetooth boards or apps.

Names: project and repository `open-discgym`; program and crate prefix `discgym`.

- **Goal and milestones:** [`docs/roadmap.md`](docs/roadmap.md). Read this first.
- **Device protocol:** [`docs/protocol.md`](docs/protocol.md).
- **Architecture and technology decisions:** [`docs/architecture.md`](docs/architecture.md).
- **Application ideas:** [`docs/applications.md`](docs/applications.md). **Research and sources:** [`docs/research.md`](docs/research.md).
- Machine-specific or private instructions may live in `CLAUDE.local.md` (gitignored).

## Language

Everything in the repository is **English**: docs, code identifiers, comments, CLI output, commit messages. User-facing texts of the application will later be translatable (i18n).

## The board is only reachable on the host

An agent in a sandbox or container sees **no USB device**. Therefore:

- **Commands that need the board** are given to the user to run on the host, as a ready-to-copy block without placeholders.
- **Code must be testable without the board:** replay raw data from `recordings/*.csv` and test against those recordings.
- **Replay is not the board:** never report "works on the board" for something that only ran on a replay.
- **Direct read access:** when `sensor` is exposed to the sandbox (`call list`), the agent can read the board itself: `sensor info|read|stream`, see [`tools/sensor/README.md`](tools/sensor/README.md).
  - The board must still be moved by a person, by hand.
  - `tools/sensor/` runs on the host as the user. Keep it read-only, change it only in separate commits and point those out.
  - Exit code 3 means missing permission: the user runs `tools/sensor/grant-access.sh` or `discgym system install` (udev rule).

## Vendor software and legal

- **No vendor files in the repository:** no binaries, extracted or decompiled files, resources (images, sounds, texts) and no code from them. Anything like that stays in `private/` (gitignored).
- **Device knowledge is allowed:** device-specific knowledge needed to operate the board as intended (report layout, scaling, filtering, zero point) may be implemented in our own code and described **in our own words** in `docs/protocol.md`. Never say where in vendor code something is.
- **Names:** use "MFT" and "Challenge Disc" only descriptively. The project is not affiliated with the manufacturer.

## Safety and health

- This is **training software, not a medical device**. Values are **personal trend values**, not norms and not diagnoses. Write outputs and docs accordingly.
- **Training is decided by people:** training content, duration and single-leg stance are decided by a physiotherapist or coach, not by the software and not by an agent.
- **Testing:** tilt the board **by hand**. Never stand on it.
- **Data stays local:** never send health or session data to external services. Recordings and session files stay local unless the user explicitly publishes them.
- **No personal data in the repository:** no names, contact details, health details or personal notes. Recordings in `recordings/` contain board data only.

## Workflow

- **Commits:** commit after every finished step.
- **git-flow:**
  - `main` holds releases (tags `vX.Y.Z`), `develop` is the integration branch.
  - Work happens in `feature/<name>` branched from `develop` and is finished with `merge --no-ff` into `develop`.
  - Releases go through `release/<version>`, urgent fixes through `hotfix/<version>` from `main`.
  - Never commit directly to `main`.
- **Remote:** managed by the repository owner. No `git remote add`, no `push` unless asked.
- **Python tools** in `tools/` use the standard library only. numpy, scipy and matplotlib are fine for analysis scripts and test oracles. Briefly justify new dependencies.
- **Rust** (see `docs/architecture.md`, "Engineering standards"):
  - Cargo workspace with pinned toolchain; run `scripts/check.sh` before every commit.
  - If the degree conversion changes, regenerate the golden values (`crates/discgym-core/tests/data/make_golden.py`).
  - SBOM, third-party licences and checksums come from the release workflow.
- **Paths:** no absolute paths in scripts. Paths are relative to the project folder.
- **Uncertainty:** mark uncertain things. A byte meaning starts as **hypothesis** in `docs/protocol.md` and becomes "confirmed" only after a targeted test (which movement, which values, which file).
- **Sources:** cite research sources as Markdown links.

## Layout

| Path | |
|---|---|
| `tools/mft_probe.py` | find the device, decode the HID descriptor, read reports and save them as CSV |
| `tools/mft_guided.py` | guided, labelled recordings for protocol tests (replayable) |
| `tools/sensor/` | read-only host tool with JSON output (`info`, `read`, `stream`); `grant-access.sh` for temporary access |
| `crates/` | Rust workspace: `discgym-core` (no GUI), `discgym` (application; `discgym system` installs system files such as the udev rule, add future ones to `ITEMS` in `crates/discgym/src/system.rs`) |
| `tests/` | pytest suite, runs without hardware |
| `Makefile` | build targets for humans (`make help`), nice level 10; without the tools on the machine it runs them in the build container |
| `container/Containerfile`, `scripts/in-container.sh` | build container: all build tools with the pinned versions, needs only podman or docker on the host |
| `scripts/check.sh` | all checks (fmt, clippy, tests, deny, ruff, pytest), same as CI |
| `recordings/` | raw recordings (hand-tilted) used as fixtures |
| `docs/` | protocol, architecture, roadmap, applications, research |
| `.casket/` | development sandbox (casket): image recipe, Rust toolchain feature |
| `70-mft-challenge-disc.rules` | udev rule for access without root; single source, embedded in `discgym` (`include_str!`) |
