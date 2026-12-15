#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""sensor - read-only access to the MFT Challenge Disc (USB 17b5:0010).

Runs on the host; can be exposed to a casket sandbox as a machine exec.
Standard library only. Read-only, never sends anything to the device.

    sensor info
    sensor read
    sensor stream [--duration S] [--interval MS] [--raw]

Output is JSON (stream: JSON Lines). Errors on stderr, exit code != 0:
    2 device missing or disconnected   3 no permission   4 timeout
    5 invalid report                   64 usage error    130/143 interrupted
"""

import argparse
import datetime
import errno
import json
import math
import os
import select
import signal
import sys
import time
from pathlib import Path

VID, PID = 0x17B5, 0x0010
REPORT_LEN = 64
TIMEOUT_S = 1.0  # per read; the board sends at 30 Hz
STREAM_DEFAULT_S = 10.0
STREAM_MAX_S = 300.0

# Conversion, own measurement (docs/protocol.md): 1 g in raw units and 0 g offset
A_1G, A_0G = 775.0, 265.0  # bytes 0-1: front/back, rises when the front (cable side) goes down
B_1G, B_0G = 812.5, 196.5  # bytes 2-3: left/right, rises when the left side goes down

SYS_HIDRAW = Path("/sys/class/hidraw")


class SensorError(Exception):
    def __init__(self, code, text):
        super().__init__(text)
        self.code = code


# --- protocol -------------------------------------------------------------


def int16_be(hi, lo):
    v = (hi << 8) | lo
    return v - 0x10000 if v & 0x8000 else v


def asin_deg(raw, zero, one_g):
    return math.degrees(math.asin(max(-1.0, min(1.0, (raw - zero) / one_g))))


def parse_report(data):
    """64-byte report -> raw values and tilt in degrees (no zero point applied).

    x = left/right, positive when the right side goes down.
    y = front/back, positive when the front (USB cable) goes down.
    """
    if len(data) != REPORT_LEN:
        raise SensorError(5, f"report has {len(data)} instead of {REPORT_LEN} bytes")
    a = int16_be(data[0], data[1])
    b = int16_be(data[2], data[3])
    return {
        "raw": {"a": a, "b": b, "byte4": data[4]},
        "deg": {"x": round(-asin_deg(b, B_0G, B_1G), 3), "y": round(asin_deg(a, A_0G, A_1G), 3)},
    }


# --- device ----------------------------------------------------------------


def read_text(p):
    try:
        return Path(p).read_text().strip()
    except OSError:
        return ""


def devices(sys_hidraw=SYS_HIDRAW):
    """hidraw directories in sysfs whose HID_ID matches the board."""
    for h in sorted(Path(sys_hidraw).glob("hidraw*")):
        for line in read_text(h / "device" / "uevent").splitlines():
            if line.startswith("HID_ID="):
                try:
                    _bus, v, p = line.split("=", 1)[1].split(":")
                    if int(v, 16) == VID and int(p, 16) == PID:
                        yield h
                except ValueError:
                    pass


def find_device(explicit=None, sys_hidraw=SYS_HIDRAW):
    path = explicit or os.environ.get("SENSOR_DEVICE")
    if path:
        if not os.path.exists(path):
            raise SensorError(2, f"device {path} does not exist (--device/SENSOR_DEVICE)")
        return path
    hits = list(devices(sys_hidraw))
    if not hits:
        raise SensorError(2, "MFT Challenge Disc (17b5:0010) not found - is the USB cable plugged in?")
    return f"/dev/{hits[0].name}"


def device_info(node, sys_hidraw=SYS_HIDRAW):
    name = os.path.basename(node)
    hid = Path(sys_hidraw) / name / "device"
    info = {"device": node, "vid": f"{VID:04x}", "pid": f"{PID:04x}"}
    for line in read_text(hid / "uevent").splitlines():
        k, _, v = line.partition("=")
        if k == "HID_NAME":
            info["name"] = v
        elif k == "HID_PHYS":
            info["phys"] = v
    try:
        usb = hid.resolve().parent.parent  # HID device -> interface -> USB device
        for k, f in (
            ("manufacturer", "manufacturer"),
            ("product", "product"),
            ("serial", "serial"),
            ("firmware_bcd", "bcdDevice"),
            ("bus", "busnum"),
            ("address", "devnum"),
        ):
            v = read_text(usb / f)
            if v:
                info[k] = v
        info["port"] = usb.name
    except OSError:
        pass
    return info


class Reader:
    """Reads 64-byte reports with a timeout. The first report is stale (buffered) and is discarded."""

    def __init__(self, node, timeout=TIMEOUT_S):
        self.node, self.timeout = node, timeout
        try:
            self.fd = os.open(node, os.O_RDONLY | os.O_NONBLOCK)
        except PermissionError:
            raise SensorError(
                3,
                f"no read permission on {node} - run tools/sensor/grant-access.sh on the host "
                "(needed after every re-plug) or install the udev rule",
            ) from None
        except FileNotFoundError:
            raise SensorError(2, f"{node} disappeared - board unplugged?") from None
        self.discarded = False

    def _read(self):
        r, _, _ = select.select([self.fd], [], [], self.timeout)
        if not r:
            raise SensorError(4, f"no data from {self.node} for {self.timeout:.1f} s")
        try:
            d = os.read(self.fd, REPORT_LEN)
        except OSError as e:
            if e.errno in (errno.ENODEV, errno.EIO, errno.ENXIO):
                raise SensorError(2, "board disconnected (read error) - check the USB cable") from e
            raise
        if not d:
            raise SensorError(2, "board disconnected (end of data)")
        return d

    def report(self):
        if not self.discarded:
            self.discarded = True
            self._read()
        return self._read()

    def close(self):
        if self.fd is not None:
            os.close(self.fd)
            self.fd = None


# --- output ----------------------------------------------------------------


def now_iso():
    return datetime.datetime.now().astimezone().isoformat(timespec="milliseconds")


def emit(obj):
    sys.stdout.write(json.dumps(obj, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def measurement(data, raw_hex=False):
    w = parse_report(data)
    obj = {"ts": now_iso(), "value": w["deg"], "unit": "deg", "raw": w["raw"]}
    if raw_hex:
        obj["report"] = bytes(data).hex()
    return obj


def cmd_info(args):
    node = find_device(args.device)
    info = device_info(node)
    reader = Reader(node)
    try:
        reader.report()
        t0, n = time.monotonic(), 0
        while time.monotonic() - t0 < 1.0:
            reader.report()
            n += 1
        info["rate_hz"] = round(n / (time.monotonic() - t0), 1)
    finally:
        reader.close()
    emit(info)


def cmd_read(args):
    reader = Reader(find_device(args.device))
    try:
        emit(measurement(reader.report(), args.raw))
    finally:
        reader.close()


def stream(reader, duration, interval_s, raw_hex=False, clock=time.monotonic):
    """Emits measurements for `duration` seconds; with an interval only the newest one per tick."""
    t0 = clock()
    due = t0
    n = 0
    while True:
        d = reader.report()
        t = clock()
        if t - t0 >= duration:
            break
        if t >= due:
            emit(measurement(d, raw_hex))
            n += 1
            due = (due + interval_s) if interval_s else t
            if due < t:
                due = t + interval_s
    return n


def cmd_stream(args):
    if not 0 < args.duration <= STREAM_MAX_S:
        raise SensorError(64, f"--duration must be between 0 and {STREAM_MAX_S:.0f} s")
    if args.interval < 0:
        raise SensorError(64, "--interval must not be negative")
    reader = Reader(find_device(args.device))
    try:
        stream(reader, args.duration, args.interval / 1000.0, args.raw)
    finally:
        reader.close()


class UsageParser(argparse.ArgumentParser):
    """argparse exits with 2 on usage errors; 2 means "device missing" here, so use 64."""

    def error(self, message):
        self.print_usage(sys.stderr)
        self.exit(64, f"{self.prog}: error: {message}\n")


def parser():
    p = UsageParser(
        prog="sensor",
        description="Read-only access to the MFT Challenge Disc (USB 17b5:0010). Tilt in degrees against "
        "gravity, no zero point applied: x>0 right side down, y>0 front (USB cable) down. "
        "Personal trend values only.",
        epilog="Exit codes: 2 device missing/disconnected, 3 no permission, 4 timeout, 5 invalid report, "
        "64 usage error.",
    )
    p.add_argument("--device", help="hidraw node instead of automatic detection (also SENSOR_DEVICE)")
    sub = p.add_subparsers(dest="cmd", required=True)
    sub.add_parser("info", help="device, IDs, firmware, port, measured rate")
    r = sub.add_parser("read", help="one measurement as JSON")
    r.add_argument("--raw", action="store_true", help="include the full 64-byte report as hex")
    s = sub.add_parser("stream", help="measurements as JSON Lines, always ends by itself")
    s.add_argument(
        "--duration",
        type=float,
        default=STREAM_DEFAULT_S,
        help=f"seconds (default {STREAM_DEFAULT_S:.0f}, max {STREAM_MAX_S:.0f})",
    )
    s.add_argument(
        "--interval", type=float, default=0, help="milliseconds between outputs (default 0 = every report, ~33 ms)"
    )
    s.add_argument("--raw", action="store_true", help="include the full 64-byte report as hex")
    return p


def main(argv=None):
    def terminate(signum, _frame):
        raise SystemExit(128 + signum)

    signal.signal(signal.SIGTERM, terminate)
    signal.signal(signal.SIGINT, terminate)
    signal.signal(signal.SIGPIPE, signal.SIG_DFL)

    args = parser().parse_args(argv)
    try:
        {"info": cmd_info, "read": cmd_read, "stream": cmd_stream}[args.cmd](args)
    except SensorError as e:
        print(f"sensor: {e}", file=sys.stderr)
        return e.code
    return 0


if __name__ == "__main__":
    sys.exit(main())
