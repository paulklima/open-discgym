# `sensor`: read the board from scripts or a sandboxed agent

`sensor` is a small read-only CLI with JSON output. It runs **on the machine the board is plugged into**.

A casket development sandbox has no USB access. There, `sensor` can be exposed as a **machine exec** (`[call.machine.sensor]` in the user's global `~/.casket/config.toml`). Inside the sandbox it is then called as `sensor …` or `call exec sensor …`.

It only reads and never sends anything to the device. Standard library only.

## What is measured

- **Device:** 2-axis accelerometer in the board, 30 Hz, 64-byte HID reports (see [`docs/protocol.md`](../../docs/protocol.md)).
- **`value`:** tilt in **degrees against gravity**, **without zero point** and unfiltered.
  - `x > 0`: right side down.
  - `y > 0`: front (side with the USB cable) down.
  - On a flat floor the board rests at about 1–1.5° (floor tilt). The mechanical stops are at about ±11°.
  - Values near ±90° mean the board is held upright or was hit (shock).
- **`raw`:**
  - `a` = bytes 0–1 (front/back), `b` = bytes 2–3 (left/right), both int16 big-endian.
  - `byte4` is unknown and rises slowly (temperature? hypothesis).
- **Shocks** can exceed 1 g. The angle is then clamped to ±90°, `raw` stays untouched.
- All values are personal trend values, not norms.

## Commands

```
$ sensor info
{"device": "/dev/hidraw7", "vid": "17b5", "pid": "0010", "name": "Lunatone MFT Sensor", "phys": "usb-…/input0", "manufacturer": "Lunatone", "product": "MFT Sensor", "serial": "…", "firmware_bcd": "0106", "bus": "3", "address": "13", "port": "3-5", "rate_hz": 30.0}

$ sensor read
{"ts": "2026-12-12T18:05:21.436+01:00", "value": {"x": -0.9, "y": 1.4}, "unit": "deg", "raw": {"a": 284, "b": 209, "byte4": 101}}

$ sensor stream --duration 3 --interval 500
{"ts": "…", "value": {"x": …, "y": …}, "unit": "deg", "raw": {…}}
…   (JSON Lines, one line every 500 ms, ends after 3 s)
```

**`stream`:**
- `--duration`: default 10 s, maximum 300 s. The stream **always** ends by itself.
- `--interval`: default 0, which outputs every report (about 33 ms apart). With a value, `stream` outputs only the newest report per tick.

**`--raw`** (with `read` and `stream`) adds the full 64-byte report as hex, for protocol checks.

**Device selection:** found automatically via VID/PID in sysfs. Override with `--device /dev/hidrawN` or `SENSOR_DEVICE`.

The first report after opening is stale (buffered) and is discarded.

## Errors

| Exit | stderr (example) | Meaning / fix |
|---|---|---|
| 2 | `not found - is the USB cable plugged in?` | board not plugged in, or unplugged while reading (`disconnected`) |
| 3 | `no read permission on /dev/hidrawN` | run `tools/sensor/grant-access.sh` on the host (needed after every re-plug) or install the udev rule `70-mft-challenge-disc.rules` |
| 4 | `no data from … for 1.0 s` | device present but silent; re-plug the board |
| 5 | `report has N instead of 64 bytes` | unexpected device or protocol |
| 64 | `--duration must be …`, `error: argument cmd: invalid choice …` | usage error: bad option value, unknown command or option (also from argparse) |
| 130/143 | – | interrupted by SIGINT/SIGTERM; the device is closed cleanly |

`no client can answer` comes from casket, not from `sensor`. It means no casket session from the host is connected right now.

## Setup (on the host)

The tool stays **in the project folder**. Nothing is installed.

1. **Access.** Choose one:
   - **Temporary:** `tools/sensor/grant-access.sh` uses `sudo setfacl` to give the current user read access to this board only. The access is gone after re-plugging or a reboot.
   - **Permanent:** install the udev rule `70-mft-challenge-disc.rules`.
2. **Expose to a casket sandbox** (optional). In `~/.casket/config.toml` on the host:
   ```toml
   [call.machine.sensor]
   program = "/absolute/path/to/project/tools/sensor/sensor"
   allow_verbs = ["info", "read", "stream"]
   ```
   Restart the sandbox afterwards. Granted names are taken over at launch.
3. **Check by hand:** `tools/sensor/sensor info`.

**Trade-off:** because the program lives in the project, the host runs exactly the code currently in the project folder, as the host user. Changes to `tools/sensor/` should therefore be separate, reviewed commits.

## Tests

`python3 -m pytest tests/test_sensor.py` runs without a board. It uses reports from `recordings/` as fixtures, a fake sysfs tree and a pipe as the device.

## Safety

Tilt the board **by hand** for tests, never stand on it.
