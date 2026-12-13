# SPDX-License-Identifier: MIT OR Apache-2.0
"""Tests for tools/sensor/sensor.py without a board: reports from recordings/ as fixtures."""

import csv
import json
import math
import os
import sys
import threading
from pathlib import Path

import pytest

PROJECT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(PROJECT / "tools" / "sensor"))
import sensor  # noqa: E402

RECORDING = PROJECT / "recordings" / "stops-20261211-174455.csv"


def reports(path=RECORDING, n=None):
    with open(path, newline="") as f:
        rows = list(csv.DictReader(f))
    out = [(r["phase"], bytes(int(r[f"b{i}"]) for i in range(64))) for r in rows]
    return out[:n] if n else out


def test_rest_is_near_zero_degrees():
    _, d = next(r for r in reports() if r[0] == "rest")
    w = sensor.parse_report(d)
    assert w["raw"]["a"] == sensor.int16_be(d[0], d[1])
    assert abs(w["deg"]["x"]) < 3 and abs(w["deg"]["y"]) < 3


def test_sign_convention():
    # large a = front down -> y > 0 ; large b = left down -> x < 0
    d = bytearray(64)
    d[0:2] = (265 + 100).to_bytes(2, "big")
    d[2:4] = (196 + 100).to_bytes(2, "big", signed=True)
    w = sensor.parse_report(bytes(d))
    assert w["deg"]["y"] > 0 and w["deg"]["x"] < 0
    assert w["deg"]["y"] == pytest.approx(math.degrees(math.asin(100 / 775)), abs=1e-3)


def test_negative_and_shock_above_1g():
    d = bytearray(64)
    d[0:2] = (-2000).to_bytes(2, "big", signed=True)
    d[2:4] = (5000).to_bytes(2, "big", signed=True)
    w = sensor.parse_report(bytes(d))
    assert w["raw"]["a"] == -2000
    assert w["deg"]["y"] == -90.0 and w["deg"]["x"] == -90.0


def test_wrong_length():
    with pytest.raises(sensor.SensorError) as e:
        sensor.parse_report(b"\0" * 10)
    assert e.value.code == 5


def fake_sysfs(tmp_path, hid_id="0003:000017B5:00000010"):
    usb = tmp_path / "devices" / "1-2"
    hid = usb / "1-2:1.0" / "0003:17B5:0010.0001"
    hid.mkdir(parents=True)
    (hid / "uevent").write_text(f"HID_ID={hid_id}\nHID_NAME=Lunatone MFT Sensor\nHID_PHYS=usb-0000:00:14.0-2/input0\n")
    for f, v in (
        ("manufacturer", "Lunatone"),
        ("product", "MFT Sensor"),
        ("bcdDevice", "0100"),
        ("busnum", "1"),
        ("devnum", "7"),
    ):
        (usb / f).write_text(v + "\n")
    cls = tmp_path / "class"
    (cls / "hidraw3").mkdir(parents=True)
    (cls / "hidraw3" / "device").symlink_to(hid)
    return cls


def test_find_device_and_info(tmp_path, monkeypatch):
    monkeypatch.delenv("SENSOR_DEVICE", raising=False)
    cls = fake_sysfs(tmp_path)
    assert sensor.find_device(sys_hidraw=cls) == "/dev/hidraw3"
    info = sensor.device_info("/dev/hidraw3", sys_hidraw=cls)
    assert info["name"] == "Lunatone MFT Sensor"
    assert info["firmware_bcd"] == "0100" and info["port"] == "1-2"


def test_device_missing(tmp_path, monkeypatch):
    monkeypatch.delenv("SENSOR_DEVICE", raising=False)
    cls = fake_sysfs(tmp_path, hid_id="0003:0000046D:0000C52B")
    with pytest.raises(sensor.SensorError) as e:
        sensor.find_device(sys_hidraw=cls)
    assert e.value.code == 2


def test_device_override(tmp_path, monkeypatch):
    p = tmp_path / "hidraw9"
    p.write_bytes(b"")
    monkeypatch.setenv("SENSOR_DEVICE", str(p))
    assert sensor.find_device() == str(p)
    monkeypatch.setenv("SENSOR_DEVICE", str(tmp_path / "missing"))
    with pytest.raises(sensor.SensorError) as e:
        sensor.find_device()
    assert e.value.code == 2


def pipe_reader(data, timeout=0.2, keep_open=False):
    r, w = os.pipe()
    reader = sensor.Reader.__new__(sensor.Reader)
    reader.fd, reader.node, reader.timeout, reader.discarded = r, "pipe", timeout, False

    def write():
        for d in data:
            os.write(w, d)
        if not keep_open:
            os.close(w)

    # The writer runs alongside the reader, so data larger than the pipe buffer cannot block.
    threading.Thread(target=write, daemon=True).start()
    return reader, w


def test_first_report_is_discarded():
    rs = [d for _, d in reports(n=3)]
    reader, _ = pipe_reader(rs)
    assert reader.report() == rs[1]
    assert reader.report() == rs[2]
    with pytest.raises(sensor.SensorError) as e:  # writer closed = device gone
        reader.report()
    assert e.value.code == 2


def test_timeout(capsys):
    reader, w = pipe_reader([], keep_open=True)
    with pytest.raises(sensor.SensorError) as e:
        reader.report()
    assert e.value.code == 4
    os.close(w)


class Clock:
    def __init__(self, step):
        self.t, self.step = 0.0, step

    def __call__(self):
        self.t += self.step
        return self.t


def test_stream_ends_by_itself(capsys):
    rs = [d for _, d in reports(n=200)]
    reader, _ = pipe_reader(rs)
    n = sensor.stream(reader, duration=1.0, interval_s=0, clock=Clock(1 / 30))
    lines = capsys.readouterr().out.splitlines()
    assert n == len(lines) and 25 <= n <= 31
    obj = json.loads(lines[0])
    assert obj["unit"] == "deg" and set(obj["value"]) == {"x", "y"} and "ts" in obj


def test_stream_interval(capsys):
    rs = [d for _, d in reports(n=200)]
    reader, _ = pipe_reader(rs)
    n = sensor.stream(reader, duration=2.0, interval_s=0.5, clock=Clock(1 / 30), raw_hex=True)
    lines = capsys.readouterr().out.splitlines()
    assert 4 <= n <= 5
    assert len(json.loads(lines[0])["report"]) == 128


def test_cli_limits(capsys):
    assert sensor.main(["stream", "--duration", "301"]) == 64
    assert sensor.main(["stream", "--duration", "0"]) == 64
    assert "300" in capsys.readouterr().err


@pytest.mark.parametrize("argv", [["bogus"], [], ["stream", "--duration", "x"], ["read", "--nope"]])
def test_cli_usage_error_exit_code(argv, capsys):
    # argparse would exit with 2, which means "device missing" for this tool.
    with pytest.raises(SystemExit) as e:
        sensor.main(argv)
    assert e.value.code == 64
    assert "error:" in capsys.readouterr().err
