# Applications: brainstorming

A collection of ideas as the basis for deciding what to build. Where the ideas come from is described in [`research.md`](research.md), sections 5–11. The technical side is in [`architecture.md`](architecture.md).

**Principles**, derived from the research:
- **Measuring ≠ playing.** Trend values come only from fixed measurement protocols. Games serve motivation; they are not measurements.
- **The physiotherapist or coach decides** what is trained, for how long and on which leg. The software only implements this and suggests nothing.
- **Personal trend values**, not norms and not diagnoses. And honestly: better on the board does not automatically mean better in everyday life.
- **External focus and autonomy:** you steer an object, not your own body. Game and difficulty are selectable.

This is training software, not a medical device.

**Rating:**
- **Benefit:** ★ to ★★★
- **Effort:**
  - S: days
  - M: 1–2 weeks
  - L: more
- **Technology:**
  - Py: Python core library / pygame-ce
  - Gd: Godot via the UDP stream

## A. Foundation (prerequisite for everything)

| # | Building block | Benefit | Effort | Tech |
|---|---|---|---|---|
| A1 | **`mftdisc` core library:** read (board/replay), degrees, zero point with stillness **and** orientation check, low-pass filter, bump detection, "no data" | ★★★ | S | Py |
| A2 | **Live view:** dot in a target, degree readout, status | ★★★ | S | Py |
| A3 | **Live stream** (UDP, JSON v1) for external programs | ★★ | S | Py |
| A4 | **Coach profile** as a file, set by the physiotherapist/coach: target size, maximum tilt, duration, breaks, leg, permitted games. The software never exceeds it | ★★★ | S | Py |
| A5 | **Safety frame** for all modes: reminder to have a chair or wall to hold on to, abort with Space or Esc, breaks. If no data arrives, clearly freeze the display | ★★★ | S | Py |

## B. Measuring (M3/M4, trend values)

| # | Mode | What | Metrics (see research §9) | Benefit | Effort |
|---|---|---|---|---|---|
| B1 | **"Hold still" test** | 30 s, two-legged or single-leg L/R, eyes open/closed. 3 trials per side, the first counts as familiarisation | SD/RMS per axis, time in the target zone, time at the stop and contacts, path length, mean angular velocity, ellipse (fixed definition) | ★★★ | M |
| B2 | **History** | chart across sessions, L/R separate, with a **personal error band** (SEM/MDC), PDF for the physiotherapist/coach, plus raw CSV | – | ★★★ | M |
| B3 | **Limits** | slowly tilt in 8 directions as far as is controllable, and hold | range per direction, symmetry L/R and front/back | ★★ | M |
| B4 | **Blind hold** | the cursor disappears after 5 s, keep holding | deviation from target without vision | ★★ | S |
| B5 | **Reaction** | target jumps at random, get there as fast as possible | reaction time, time to target, overshoot, time to settle | ★★ | M |
| B6 | **Follow the track** | dot follows a slow path (sine, figure eight) | mean distance per axis | ★ | S |
| B7 | **Personal measurement error** | one-off series of several measurements on a stable day → threshold for "probably a real change" | SEM, MDC | ★★★ | S |

## C. Practice with feedback (between measuring and playing)

| # | Idea | Benefit | Effort | Tech |
|---|---|---|---|---|
| C1 | **Audio feedback:** pitch follows the deviation from the target. Works without looking at the screen, with "cursor off, sound only" | ★★★ | S | Py |
| C2 | **Hold the target zone** with selectable target size. Gently adapted, and the adaptation is **shown**. A fixed variant is always available alongside | ★★ | S | Py |
| C3 | **Dose the feedback:** always, fading, or summary only, as an option | ★★ | S | Py |
| C4 | **On-screen perturbations:** a "gust of wind" moves the target. Correction and overshoot are measured. Purely visual, so no mechanical risk | ★★ | M | Py |

## D. Games: own ideas, external focus

All original designs, no clones of specific games.

| # | Idea | Control | Benefit (motivation) | Effort | Tech |
|---|---|---|---|---|---|
| D1 | **Carry the tray:** a glass of water on a tray must not spill. The water surface shows the tilt. Variants: several glasses, candle in the wind | 2D tilt, steady | ★★★ | S–M | Py |
| D2 | **Marble course:** a ball rolls over a surface that you tilt. The course is generated, but with a **fixed seed** so that tracks are repeatable and times comparable | 2D | ★★★ | M (2D) / L (3D) | Py → Gd |
| D3 | **Glider:** a glider flies through rings. Tilting sideways steers, forward/backward controls altitude | 2 axes | ★★ | M | Gd |
| D4 | **Downhill slalom:** pass through gates, lateral axis only. Single-leg with its own, visible sensitivity | 1 axis | ★★ | S–M | Py |
| D5 | **Lighthouse:** guide boats through fog with a beam of light (direction = tilt). Holding steady is rewarded | 2D, steady | ★★ | M | Py |
| D6 | **Water the garden:** swing a watering can over flower beds, each bed needs a certain amount. Holding steady for a long time counts | 2D, holding | ★★ | S–M | Py |
| D7 | **Paint by tilting:** trace shapes (circle, figure eight, star). Doubles as exercise B6 in game form | 2D | ★ | S | Py |
| D8 | **Rhythm:** tilt to target points in time with the music | 2D, timing | ★ | M | Py |
| D9 | **Two players** (second board or taking turns): co-op, e.g. balancing a raft together | 2D | ★ | L | Gd |
| D10 | **Pressure Washer:** blast a dirty surface clean (patio, car, graffiti wall). The tilt aims the jet; dirt only comes off if you stay **steady on one spot**. Satisfying before/after effect, percentage "clean" as progress. Variants: stubborn stains (hold longer), uncover patterns | 2D, hold steady | ★★★ | S–M | Py |

Common to all games:
- the coach profile applies
- sensitivity, axes and dead zone are visibly adjustable
- personal bests and streaks
- short rounds with breaks
- **no** game value is reported as a measurement

## E. Third-party games via joystick (M5, low priority: comes almost for free with the core library)

| # | Idea | Benefit | Effort | Tech |
|---|---|---|---|---|
| E1 | **Virtual joystick** (uinput) with dead zone, sensitivity (reference: vendor ×1 to ×5), clamping and axis selection | ★★ | S | Py |
| E2 | Profiles for suitable free games: ball-tilting games, racing games, flight games (see research §3) | ★★ | S | config |
| E3 | **Log in the background** while a third-party game runs. This is only an activity log, not a measurement | ★ | S | Py |

## G. Sessions, training plan and progress (high priority)

This is about sticking with it and the long-term history, not about individual measurements. Every activity on the board is recorded, whether measurement, exercise or game.

| # | Building block | What | Benefit | Effort |
|---|---|---|---|---|
| G1 | **Session log** | per activity: date and time, type (measurement, exercise, game), name, leg (both/L/R), eyes, duration, breaks, aborts, raw-data CSV. All local | ★★★ | S |
| G2 | **Training plan as a file** | the physiotherapist/coach specifies it, the user enters it: which exercise, which leg, how long, how often, on which days, from when. The software **suggests nothing and changes nothing**, it only displays | ★★★ | S |
| G3 | **"Today"** | target vs. actual as a checklist. The session runs guided: PREVIEW → Enter → countdown → beep (as in the guided recording tool `tools/mft_guided.py`), with breaks according to the training plan. Abort at any time | ★★★ | M |
| G4 | **Weekly and monthly overview** | how often, how long, which exercises, per leg, against the target from the training plan | ★★★ | S |
| G5 | **Count events** (own definitions, to be validated first) | **Balance lost:** stop reached (edge on the floor, about ±10–11°) or edge contacts per minute; stepping off or bump (deflection beyond the stop). **Wobble:** share of fast oscillation, about 3–12 Hz, per minute or as a fraction of time. **Corrections:** threshold crossings and mean time to return to the target | ★★★ | M |
| G6 | **Progress** | G5 and the metrics from B1 over time, L/R separate, with a personal error band. Phrased as a personal trend ("fewer edge contacts than 4 weeks ago"), no "healthy/ill" judgement | ★★★ | M |

**On G5, to be honest:** "wobble" and "balance lost" are our own definitions (hypotheses). Edge contacts and time at the edge are documented in the literature for wobble boards (research §9, Williams & Bentman 2014). There is no validated metric for wobble derived from a 30 Hz board tilt signal. We set the thresholds ourselves and check them first with hand tests (shake the board by hand, or let it drop onto the stop), only then in real training.

## F. Later, optional

- **Second sensor on the trunk** (e.g. a phone or an IMU via UDP) to detect evasive movements, as TecnoBody does.
- **A week at a glance:** how often and how long you practised, as adherence for yourself.
- **Check metrics against open datasets**, for example ihds_balance or the Quijoux code (MIT).

## Suggested order

1. **A1–A5**: core library, live view, stream, coach profile, safety. That is M2. Plus the spike from [`architecture.md`](architecture.md).
2. **G1 + G2 + G3**: record sessions, training plan, "Today" with guided flow.
3. **B1 + B7 + G5**: "Hold still" test, personal measurement error, events (edge contacts, wobble).
4. **G4 + G6 + B2**: overview, progress, PDF for the physiotherapist/coach.
5. **D10 Pressure Washer** and **D1 Carry the tray** with **C1 audio feedback**: the first games; they count as activity in G1.
6. **E1** joystick: on the side.
7. More games and measurement modes as desired and based on feedback from physiotherapists/coaches.

**Questions to clarify with a physiotherapist/coach:**
- Which measurement conditions? Two-legged, single-leg, eyes closed? From when?
- Duration and number of trials.
- Which maximum tilt and which breaks apply in the profile?
- Which report format helps: a one-page PDF? Which metrics?
- Training plan: which exercises, which leg, how long, how often per week? What from when? (For G2.)
- How should edge contacts and wobble be interpreted, and are they wanted at all?
