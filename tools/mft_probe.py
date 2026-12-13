#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""mft_probe - first look at the MFT Challenge Disc (USB 17b5:0010) on Linux.

Python standard library only, nothing to install. Strictly read-only
(sysfs, /dev/hidraw*), never sends anything to the device.

    python3 tools/mft_probe.py                 # device, interfaces, driver, hidraw node
    python3 tools/mft_probe.py --descriptor    # HID report descriptor, raw + decoded
    python3 tools/mft_probe.py --read 20       # read reports for 20 s (tilt the board!)
    python3 tools/mft_probe.py --read 20 --csv recordings/tilt.csv

Without the udev rule (see 70-mft-challenge-disc.rules) --descriptor and
--read may need sudo or tools/sensor/grant-access.sh.

Exit codes of --read (as tools/sensor): 2 board missing or unplugged, 3 no permission,
4 no data.
"""

from __future__ import annotations

import argparse
import csv
import os
import select
import sys
import time
from pathlib import Path

VID, PID = 0x17B5, 0x0010
SYS_USB = Path("/sys/bus/usb/devices")
SYS_HIDRAW = Path("/sys/class/hidraw")


def read_text(p: Path) -> str:
    try:
        return p.read_text(errors="replace").strip()
    except OSError:
        return "?"


def hex_int(text: str, default: int = 0) -> int:
    """sysfs hex value; `default` when missing or unreadable ("?")."""
    try:
        return int(text, 16)
    except ValueError:
        return default


# --------------------------------------------------------------------------- device


def usb_devices():
    for d in sorted(SYS_USB.glob("*")):
        if read_text(d / "idVendor").lower() == f"{VID:04x}" and read_text(d / "idProduct").lower() == f"{PID:04x}":
            yield d


def hidraw_nodes():
    """hidraw nodes whose HID_ID matches the board."""
    for h in sorted(SYS_HIDRAW.glob("hidraw*")):
        uevent = read_text(h / "device" / "uevent")
        for line in uevent.splitlines():
            if line.startswith("HID_ID="):
                try:
                    _bus, v, p = line.split("=", 1)[1].split(":")
                    if int(v, 16) == VID and int(p, 16) == PID:
                        yield h
                except ValueError:
                    continue


CLASSES = {0x03: "HID", 0x02: "CDC (serial port)", 0x0A: "CDC data", 0xFF: "vendor specific"}


def overview():
    found = False
    for d in usb_devices():
        found = True
        print(f"USB device {d.name}")
        for f in ("manufacturer", "product", "serial", "version", "bcdDevice", "speed", "bMaxPower"):
            print(f"  {f:13} {read_text(d / f)}")
        for itf in sorted(d.glob(f"{d.name}:*")):
            cls = hex_int(read_text(itf / "bInterfaceClass"))
            driver = (itf / "driver").resolve().name if (itf / "driver").exists() else "- (no driver bound)"
            print(
                f"  Interface {itf.name}: class {cls:#04x} {CLASSES.get(cls, '')}, "
                f"Sub {read_text(itf / 'bInterfaceSubClass')}, Prot {read_text(itf / 'bInterfaceProtocol')}, "
                f"endpoints {read_text(itf / 'bNumEndpoints')}, driver {driver}"
            )
            for ep in sorted(itf.glob("ep_*")):
                print(
                    f"    {ep.name}: {read_text(ep / 'type')}, {read_text(ep / 'direction')}, "
                    f"max {hex_int(read_text(ep / 'wMaxPacketSize'))} bytes, "
                    f"interval {read_text(ep / 'interval')}"
                )
    if not found:
        print("Board not found (17b5:0010). Plugged in? `lsusb | grep 17b5`")
        return
    nodes = list(hidraw_nodes())
    if nodes:
        for h in nodes:
            dev = Path("/dev") / h.name
            ok = os.access(dev, os.R_OK)
            print(f"hidraw: {dev}  ({'readable' if ok else 'NOT readable - udev rule, grant-access.sh or sudo'})")
    else:
        print("No hidraw node - probably not HID. Then: `lsusb -v -d 17b5:0010` and capture with usbmon/Wireshark.")


# --------------------------------------------------------------------------- descriptor

USAGE_PAGES = {
    0x01: "Generic Desktop",
    0x02: "Simulation",
    0x05: "Game",
    0x06: "Generic Device",
    0x07: "Keyboard",
    0x08: "LED",
    0x09: "Button",
    0x0D: "Digitizer",
    0x20: "Sensor",
    0xFF00: "Vendor 0xFF00",
}
GD_USAGES = {
    0x01: "Pointer",
    0x02: "Mouse",
    0x04: "Joystick",
    0x05: "Gamepad",
    0x30: "X",
    0x31: "Y",
    0x32: "Z",
    0x33: "Rx",
    0x34: "Ry",
    0x35: "Rz",
    0x36: "Slider",
    0x39: "Hat switch",
}
MAIN = {0x8: "Input", 0x9: "Output", 0xB: "Feature", 0xA: "Collection", 0xC: "End Collection"}
GLOBAL = {
    0x0: "Usage Page",
    0x1: "Logical Min",
    0x2: "Logical Max",
    0x3: "Physical Min",
    0x4: "Physical Max",
    0x5: "Unit Exponent",
    0x6: "Unit",
    0x7: "Report Size",
    0x8: "Report ID",
    0x9: "Report Count",
    0xA: "Push",
    0xB: "Pop",
}
LOCAL = {0x0: "Usage", 0x1: "Usage Min", 0x2: "Usage Max"}


def decode_descriptor(b: bytes):
    """Short parser following HID 1.11, section 6.2.2 (short items only)."""
    i, depth, page = 0, 0, 0
    while i < len(b):
        pre = b[i]
        if pre == 0xFE:  # Long Item
            n = b[i + 1]
            print(f"{'  ' * depth}Long Item ({n} bytes)")
            i += 3 + n
            continue
        size = (0, 1, 2, 4)[pre & 0x3]
        kind, tag = (pre >> 2) & 0x3, pre >> 4
        raw = b[i + 1 : i + 1 + size]
        value = int.from_bytes(raw, "little", signed=False) if raw else 0
        svalue = int.from_bytes(raw, "little", signed=True) if raw else 0
        i += 1 + size
        if kind == 0:
            name = MAIN.get(tag, f"Main {tag:#x}")
            if name == "End Collection":
                depth = max(0, depth - 1)
            extra = ""
            if name in ("Input", "Output", "Feature"):
                extra = (
                    " ("
                    + ", ".join(
                        [
                            "Const" if value & 1 else "Data",
                            "Var" if value & 2 else "Array",
                            "Rel" if value & 4 else "Abs",
                        ]
                    )
                    + ")"
                )
            print(f"{'  ' * depth}{name}{'' if name == 'End Collection' else f' {value:#x}'}{extra}")
            if name == "Collection":
                depth += 1
        elif kind == 1:
            name = GLOBAL.get(tag, f"Global {tag:#x}")
            if name == "Usage Page":
                page = value
                print(f"{'  ' * depth}{name} {value:#x} {USAGE_PAGES.get(value, '')}")
            elif name in ("Logical Min", "Logical Max", "Physical Min", "Physical Max"):
                print(f"{'  ' * depth}{name} {svalue}")
            else:
                print(f"{'  ' * depth}{name} {value}")
        elif kind == 2:
            name = LOCAL.get(tag, f"Local {tag:#x}")
            text = GD_USAGES.get(value, "") if page == 0x01 else ""
            print(f"{'  ' * depth}{name} {value:#x} {text}")


def descriptor():
    nodes = list(hidraw_nodes())
    if not nodes:
        print("No hidraw node found.")
        return
    for h in nodes:
        p = h / "device" / "report_descriptor"
        try:
            b = p.read_bytes()
        except OSError as e:
            print(f"{p}: {e} - try with sudo")
            continue
        print(f"== {h.name}: report descriptor, {len(b)} bytes")
        print(" ".join(f"{x:02x}" for x in b))
        print()
        decode_descriptor(b)


# --------------------------------------------------------------------------- reading


def read_reports(seconds: float, csv_path: str | None) -> int:
    """Prints (and optionally saves) reports. Exit code: 0 ok, 2 no board/unplugged, 3 no permission."""
    nodes = list(hidraw_nodes())
    if not nodes:
        print("No hidraw node found. Plugged in? `lsusb | grep 17b5`")
        return 2
    dev = Path("/dev") / nodes[0].name
    try:
        fd = os.open(dev, os.O_RDONLY | os.O_NONBLOCK)
    except PermissionError:
        print(f"{dev} not readable - run tools/sensor/grant-access.sh or `discgym system install` (udev rule).")
        return 3
    except OSError as e:
        print(f"{dev}: {e.strerror} - re-plug the board.")
        return 2
    print(f"Reading {dev} for {seconds:g} s - slowly tilt the board front/back, then left/right.")
    print("Columns: time [s] · length · bytes (changed bytes in [brackets])")
    writer, fh = None, None
    lost = None
    if csv_path:
        fh = open(csv_path, "w", newline="")  # noqa: SIM115 - closed in the finally block
        writer = csv.writer(fh)
    t0, last, n, t = time.monotonic(), None, 0, 0.0
    try:
        while (t := time.monotonic() - t0) < seconds:
            r, _, _ = select.select([fd], [], [], 0.5)
            if not r:
                continue
            data = os.read(fd, 64)
            n += 1
            if writer:
                writer.writerow([f"{t:.4f}", len(data), *data])
            if data != last:
                parts = []
                for k, x in enumerate(data):
                    changed = last is None or k >= len(last) or last[k] != x
                    parts.append(f"[{x:02x}]" if changed and last is not None else f" {x:02x} ")
                print(f"{t:8.3f}  {len(data):3}  {''.join(parts)}")
                last = data
    except KeyboardInterrupt:
        pass
    except OSError as e:  # e.g. unplugged while reading (ENODEV)
        lost = e.strerror
    finally:
        os.close(fd)
        if fh:
            fh.close()
    print(
        f"\n{n} Reports in {min(t, seconds):.1f} s ≈ {n / max(t, 1e-6):.0f} Hz"
        + (f" · CSV: {csv_path}" if csv_path else "")
    )
    if lost:
        print(f"Reading stopped: {lost} - was the board unplugged?")
        return 2
    if n == 0:
        print(
            "No data. The board sends on its own without a start command (docs/protocol.md): "
            "re-plug it and check the cable."
        )
        return 4
    return 0


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--descriptor", action="store_true", help="print the HID report descriptor")
    ap.add_argument("--read", type=float, metavar="SEC", help="read reports for SEC seconds")
    ap.add_argument("--csv", help="also save raw data as CSV (with --read)")
    ap.add_argument("--selftest", action="store_true", help=argparse.SUPPRESS)
    a = ap.parse_args(argv)
    if a.selftest:  # example descriptor of a 2-axis joystick
        decode_descriptor(
            bytes.fromhex(
                "05010904a1010901a100093009311500260004750a9502810275069501810305090901"
                "15002501750195018102750795018103c0c0"
            )
        )
        return 0
    if a.descriptor:
        descriptor()
    elif a.read:
        return read_reports(a.read, a.csv)
    else:
        overview()
    return 0


if __name__ == "__main__":
    sys.exit(main())
