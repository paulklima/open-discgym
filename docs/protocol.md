# Protocol of the MFT sensor (USB `17b5:0010`)

This description is our own work, written in our own words.

**Sources:**
- **Observation at the USB interface:**
  - early runs without a fixed sequence: `recordings/tilt.csv`, `tilt-hand.csv`, `axes-20261211-173308.csv`
  - **guided tests:** `axes-20261211-174115`, `stops-…-174455`, `circle-…-174734`, `upright-…-174940`, `rotate-…-175202`, `shock-…-175451`, `drift-…-175557`, each as `.csv` and `.meta.json`
  - All runs were moved by hand, the board was never loaded. "Front" is the side with the USB cable, pointing away from the body. Evaluated in replay only.
- **Reference behaviour:** how the original software processes the sensor values, described as behaviour.

**Status in the tables:**

| Status | meaning |
|---|---|
| **confirmed** | backed by a targeted test, with test, values and file |
| **reference** | this is how the original software processes it |
| **hypothesis** | derived, not yet specifically tested |
| **refuted** | the assumption turned out to be wrong |

**Note on the evaluation:** In the guided tests the board was often tilted already during the `waiting` or `countdown` phase, and usually held for only about 2 s. Therefore **calm plateaus** were evaluated: at least 0.5–1 s, fluctuation ≤ 4–6. Which phase name is in the file does not matter for this.

## Transport

| | | Status |
|---|---|---|
| Class | HID, vendor-defined (usage page `0xFF00`), driver `usbhid` → `/dev/hidrawN` | confirmed (`recordings/descriptor.txt`; driver and hidraw node seen with `tools/mft_probe.py`, output not stored) |
| Reports | input 64 bytes (EP `0x81`), output 64 bytes (EP `0x02`), no report ID, interval 1 ms | confirmed (`lsusb-v.txt`) |
| Start | sends **without a start command** | confirmed (all runs) |
| Writing to the device | **never.** The original software does not write to the device either | reference |
| Rate | **30.04 Hz**, intervals 32–34 ms. In 22,549 reports there was one gap of 67 ms, i.e. one missing report (`circle`, t = 70.7 s) | confirmed (host clock, 7 files) |
| Validation | process only reports of full length. There is no checksum and no counter | reference |
| Dropout | The original software reports a disconnect after some time without reports and reconnects. Otherwise it does not check the USB stream and does not pause | reference |
| First report | is stale (already in the buffer) → discard | hypothesis (`tools/mft_guided.py` already discards it) |

## Input report

| Byte | Format | Meaning | Values | Status |
|---|---|---|---|---|
| 0–1 | int16, big-endian | **a = front/back.** The raw value rises when the front edge (cable side) goes down | 1 g = 775, 0 g at 265 | **confirmed**:<br>· `axes` front +37…+49<br>· `stops` front +147, back −159<br>· `upright` front down 1040, back down −510 |
| 2–3 | int16, big-endian | **b = left/right.** The raw value rises when the left edge goes down | 1 g = 812.5, 0 g at 196.5 | **confirmed**:<br>· `stops` left +150, right −155<br>· `upright` left down 1009, right down −616 |
| 4 | uint8 | not used by the original software. Changes slowly: rises by about 1 in 15 min, independent of a/b (temperature?) | 98–107 | reference (unused). Meaning: hypothesis |
| 5–6 | int16, big-endian | **not a separate axis**, but c = 0.8306 · b + 526.95. Residual σ 0.53, holds over ±1 g | – | **confirmed** (`upright`, all 22,549 reports) |
| 7–63 | – | unused, constant. The pattern is identical in 10 recordings | – | confirmed for one plug-in session. **Open after re-plugging** |

**Sensor:** a **2-axis accelerometer**, **confirmed**:
- `upright`: ±1 g on a and b.
- Upside down nothing changes, so there is no Z axis.
- `shock`: when the board is pushed, a peaks at +233. That is beyond the mechanical stop and cannot be reached by tilting.
- The sensor therefore **also measures shocks and pushes**, not just tilt.

The assumption "c is the gravity axis" is **refuted**.

**Tilt in degrees:**
- front: θ = asin((a − 265) / 775), left: θ = asin((b − 196.5) / 812.5)
- That is about **0.07° per raw value**; ±160 raw values correspond to about ±11.4–11.9°.
- **confirmed** at two points, at 0 g and ±1 g (`upright`). Whether the characteristic is linear in between is **open**; the `angles` test checks this.

## Reference processing (behaviour of the original software)

Status **reference** unless noted otherwise. Described as observed behaviour, as needed to operate the device as intended.

1. **Smoothing:** an exponential low-pass per axis: x += (new − x)/4. At 30 Hz the time constant is about 0.12 s. No further filtering follows.
2. **Axes:**
   - Screen X comes from −b, screen Y from −a.
   - On the board this means: **tilt right → +X, tilt front → −Y**. Confirmed by `axes`, `stops` and `circle` (direction of rotation matches).
   - Screen Y counts downward, so tilting to the front moves the dot **up**.
3. **Zero point:**
   - Set only at start-up (on a button press) and via a separate calibration button, **not** before each test, training or game.
   - Condition: 20 consecutive calm reports. Calm means that after the filter |Δa| + |Δb| changed by at most 5. The zero point is the mean of these 20 reports; there is no time limit and no tracking.
   - On the board this is reached in every rest phase after 0.63–0.67 s. After the filter Δ is at most 0.64, so the threshold of 5 has a large margin (**confirmed**, `drift`).
   - ⚠️ **Weakness:** the condition only checks that the board is still, not that it is level. A held tilt and slow tilting below about 11°/s also count as "calm". In `stops` the zero point would have been set at the front mechanical stop: 402/191.
4. **Range:** about ±160 raw values around the zero point, one side 164. Each side is normalised separately. This matches the mechanical stops of 147–161 (**confirmed**, `stops`).
5. **Mapping:**
   - The deflection is mapped onto a circle with a factor of 1.1 and clipped radially.
   - No deadzone, no conversion to degrees; only pixels or fractions of the radius.
6. **Sensitivity:** depending on the mode, the normalised deflection is additionally scaled and then clipped radially.
7. **Calibration** (axis swap, sign, range): fixed for the USB sensor. **Only the zero point** is set.

## Characteristics (raw value units, own trend values)

| | Value | Status |
|---|---|---|
| Noise at rest | σ 0.53 (a) and 0.53 (b) raw, about 0.04°. After the reference ¼ low-pass: 0.29 / 0.28. White noise | confirmed (`drift`) |
| Drift | ≤ 0.34 raw values per minute, below 0.03°/min | confirmed (`drift`, 60 s) |
| Mechanical stops relative to rest | a +147 / −159, b +150 / −155, about ±11° | confirmed (`stops`) |
| Hitting a stop | the impact reads beyond the stop for a moment. In `live-hand-20261213` (stops hit by hand) readings above 12.5° come in 11 runs of 1–7 consecutive reports; 29 reports between 12.5° and 15° absolute (13 on x, 16 on y), up to 14.9°; 18 axis values above 15°. Not a real tilt of a board lying on the floor | confirmed (`live-hand-20261213`, asin of a/b) |
| Rest value | moves with the **tilt of the surface**, not due to drift. When the board is rotated it describes a circle of about 21 raw values, about 1.5° | confirmed (`rotate`) |
| Rest value on a level surface | 284.5 / 209, compared with 0 g at 265 / 196.5. A board-fixed offset of about 1.4° / 0.9°, either mounting position or rest position of the dome | confirmed (`rotate` + `upright`) |
| Shocks | tapping: b −46 … +28 over 1–2 reports, calm again after about 0.3 s. Pushing: a up to +233 | confirmed (`shock`) |

## Background for own processing

What the device data implies for any software that processes it. What open-discgym actually implements (zero point, live smoothing, shock flag, "no data") is described in [`architecture.md`](architecture.md), "Zero point and shocks" and "Filter for the live signal".

- **First report:** it is stale (hypothesis, see Transport), so discarding it is safe.
- **Degrees:** asin of a/b with the formula above.
- **Dropouts:** the board sends at 30 Hz, so a gap of more than a few reports means no data. The reference does not show this for USB.
- **Zero point:** the reference condition (20 calm reports) only checks stillness. A held tilt also passes it (see the weakness above), so a position check is needed in addition.
- **Smoothing:** the reference ¼ low-pass is one option; it delays the signal by about 80 ms (filter study in [`architecture.md`](architecture.md)).
- **Shocks:** the sensor measures acceleration, so pushes, taps and hitting a stop can read beyond the mechanical stop (see Characteristics). They should be detected and flagged, not silently smoothed away.
- **Measurements:** compute them in degrees, unfiltered or with a fixed, documented zero-phase filter, always the same way, with the noise floor reported alongside.

The values are personal trend values, not norm values.

## Open

| Question | How |
|---|---|
| Is the characteristic linear between 0 and 1 g; does the degree formula hold at 5°, 10° and 15°? | `angles` (phone spirit level) |
| Do bytes 7–63 stay the same after re-plugging? | unplug and replug twice, each time `mft_probe.py --read 5` |
| Is the first report stale? | `mft_probe.py --read 5` right after plugging in, without discarding |
| Byte 4 = temperature? | irrelevant for the software, only if convenient |

**Done:** `axes`, `stops`, `circle`, `upright`, `rotate`, `shock`, `drift`, reference processing.
