# Applications: brainstorming

A collection of ideas as the basis for deciding what to build. Where the ideas come from is described in [`research.md`](research.md), sections 5–11. The technical side is in [`architecture.md`](architecture.md).

**Scope** (see [`roadmap.md`](roadmap.md)): live view, recording with analysis, games, joystick. **No exercise programmes, training plans or guided tests.** What someone trains is decided by them and their physiotherapist or coach.

**Principles**, derived from the research:
- **Analysing ≠ playing.** Summary values come from recordings with documented definitions. Games serve motivation; their scores are not measurements.
- **Personal trend values**, not norms and not diagnoses. And honestly: better on the board does not automatically mean better in everyday life.
- **External focus and autonomy:** you steer an object, not your own body. Game and difficulty are selectable.

This is training software, not a medical device.

**Rating:**
- **Benefit:** ★ to ★★★
- **Effort:**
  - S: days
  - M: 1–2 weeks
  - L: more

## A. Foundation (prerequisite for everything)

| # | Building block | Benefit | Effort |
|---|---|---|---|
| A1 | **`discgym-core` library:** read (board/replay), degrees, zero point with stillness **and** orientation check, low-pass filter, bump detection, "no data" | ★★★ | S |
| A2 | **Live view:** dot in a target, degree readout, trace, status | ★★★ | S |
| A3 | **Live stream** (UDP, JSON v1) for external programs. Not implemented; later, no milestone yet | ★★ | S |
| A4 | **Safety frame** for all modes: hint to have a chair or wall to hold on to, abort with Space or Esc. If no data arrives, clearly freeze the display | ★★★ | S |
| A5 | **Audio feedback** (option in the live view): pitch follows the tilt, works without looking at the screen | ★★ | S |

## B. Recording and analysis (M3/M4)

The user records whatever they do on the board; the software does not prescribe what. Each recording keeps the raw reports in a versioned format and gets one summary row.

**Comparable trends need fixed, stored conditions** ([`research.md`](research.md), section 11, conclusions 2 and 12). Each recording therefore stores device, zero point and filter parameters, plus **structured, optional conditions** (duration preset, stance, eyes, free label) that the user or their physiotherapist or coach enters. The history (B4) compares only recordings with identical conditions and always shows the noise floor and the personal error band (B5). The software still prescribes nothing.

| # | Building block | What | Benefit | Effort |
|---|---|---|---|---|
| B1 | **Recording** | start/stop from the live view; structured, optional conditions (duration preset, stance, eyes) plus a free label (e.g. "game"); versioned raw format + summary row. All local | ★★★ | S |
| B2 | **Summary values** (see research §9) | SD/RMS per axis, path length, mean angular velocity, time in a zone, time at the stop and edge contacts, ellipse (fixed definition). Shock frames are excluded or flagged, never counted as range or edge contact; noise floor reported alongside | ★★★ | M |
| B3 | **Events** (own definitions, to be validated first) | **Edge contact:** stop reached (about ±10–11°). **Bump:** deflection beyond the stop. **Wobble:** share of fast oscillation, about 3–12 Hz | ★★ | M |
| B4 | **History** | chart of summary values across recordings **with identical conditions**, with a **personal error band** (SEM/MDC), PDF/PNG plus CSV | ★★★ | M |
| B5 | **Personal measurement error** | from several recordings under the same conditions → threshold for "probably a real change" | ★★ | S |
| B7 | **Backup and restore** | settings and recordings as one `.zip` with manifest (versions, checksums); import verifies checksums, migrates older formats (once a second format exists), saves a safety copy of the current state first, supports `--dry-run`. CLI and buttons in the window | ★★★ | S |
| B6 | **FIT export** (optional) | a recording as a `.fit` file that the user imports by hand into Garmin Connect, Strava or intervals.icu (research §14). No upload from the app | ★★ | S |

**On B3, to be honest:** "wobble" and edge contacts as counted here are our own definitions (hypotheses). Edge contacts and time at the edge are documented for wobble boards (research §9, Williams & Bentman 2014). There is no validated wobble metric for a 30 Hz tilt signal. Thresholds are checked first with hand tests (shake the board by hand, let it drop onto the stop).

## D. Games: own ideas, external focus

All original designs, no clones of specific games.

| # | Idea | Control | Benefit (motivation) | Effort |
|---|---|---|---|---|
| D1 | **Carry the tray:** a glass of water on a tray must not spill. The water surface shows the tilt. Variants: several glasses, candle in the wind | 2D tilt, steady | ★★★ | S–M |
| D2 | **Marble course:** a ball rolls over a surface that you tilt. The course is generated, but with a **fixed seed** so that tracks are repeatable and times comparable | 2D | ★★★ | M (2D) / L (3D) |
| D3 | **Glider:** a glider flies through rings. Tilting sideways steers, forward/backward controls altitude | 2 axes | ★★ | M |
| D4 | **Downhill slalom:** pass through gates, lateral axis only. Single-leg with its own, visible sensitivity | 1 axis | ★★ | S–M |
| D5 | **Lighthouse:** guide boats through fog with a beam of light (direction = tilt). Holding steady is rewarded | 2D, steady | ★★ | M |
| D6 | **Water the garden:** swing a watering can over flower beds, each bed needs a certain amount. Holding steady for a long time counts | 2D, holding | ★★ | S–M |
| D7 | **Paint by tilting:** trace shapes (circle, figure eight, star) | 2D | ★ | S |
| D8 | **Rhythm:** tilt to target points in time with the music | 2D, timing | ★ | M |
| D9 | **Two players** (second board or taking turns): co-op, e.g. balancing a raft together | 2D | ★ | L |
| D10 | **Pressure Washer:** blast a dirty surface clean (patio, car, graffiti wall). The tilt aims the jet; dirt only comes off if you stay **steady on one spot**. Satisfying before/after effect, percentage "clean" as progress. Variants: stubborn stains (hold longer), uncover patterns | 2D, hold steady | ★★★ | S–M |

Common to all games:
- sensitivity, axes and dead zone are visibly adjustable
- personal bests and streaks
- short rounds with breaks
- **no** game value is reported as a measurement

## E. Joystick (M5)

| # | Idea | Benefit | Effort |
|---|---|---|---|
| E1 | **Virtual gamepad:** Linux via uinput; Windows needs a virtual-controller driver (to be decided). Dead zone, sensitivity, clamping, axis selection and inversion | ★★★ | S (Linux) / M (Windows) |
| E2 | Profiles for suitable free games: ball-tilting, racing and flight games (see research §3) | ★★ | S |
| E3 | **Record in the background** while a third-party game runs (B1 with label "joystick") | ★ | S |

## F. Later, optional

- **Second sensor on the trunk** (e.g. a phone or an IMU via UDP) to detect evasive movements, as TecnoBody does.
- **Check summary values against open datasets**, for example ihds_balance or the Quijoux code (MIT).

## Not planned

Guided tests and exercises were part of earlier brainstorming and are out of scope: "hold still" test protocols, limits of stability in 8 directions, blind hold, reaction tasks, follow-the-track, coach profiles, training plans, "Today" checklists.

## Suggested order

The milestones and their order are defined in [`roadmap.md`](roadmap.md); this list follows it. **Order of M4/M5 to be confirmed by the owner.**

1. **A1, A2, A4**: core library, live view, safety frame. That is M2 (done on Linux).
2. **M3**, in this order: data folder and versioned recording format with **B1** recording; **B2** summary values; **B7** backup and restore.
3. **B4 + B5 + B3**: history, personal measurement error, events (M4).
4. **E1** joystick on Linux, then a Windows hand test on the board and the Windows driver decision (M5).
5. **D10 Pressure Washer** and **D1 Carry the tray**, optionally with **A5 audio feedback**: the first games (M6).
6. More games as desired. **A3** live stream and **B6** FIT export when needed (no milestone yet).
