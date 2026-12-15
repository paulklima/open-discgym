# SPDX-License-Identifier: MIT OR Apache-2.0
"""Tests for tools/mft_probe.py without a board: fake sysfs trees and a pipe as device."""

import errno
import os
import sys
from pathlib import Path

PROJECT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(PROJECT / "tools"))
import mft_probe as probe  # noqa: E402


def fake_hidraw(root: Path, name: str, hid_id: str) -> Path:
    d = root / name / "device"
    d.mkdir(parents=True)
    (d / "uevent").write_text(f"DRIVER=hid-generic\nHID_ID={hid_id}\n")
    return root / name


def test_selftest_decodes_descriptor(capsys):
    assert probe.main(["--selftest"]) == 0
    out = capsys.readouterr().out
    assert "Usage Page 0x1 Generic Desktop" in out
    assert "Usage 0x4 Joystick" in out
    assert "Logical Max 1024" in out
    assert "End Collection" in out


def test_hidraw_nodes_skip_malformed_ids(tmp_path, monkeypatch):
    fake_hidraw(tmp_path, "hidraw0", "0003:0000046D:0000C52B")
    fake_hidraw(tmp_path, "hidraw1", "garbage")
    fake_hidraw(tmp_path, "hidraw2", "0003:XYZ:0010")
    board = fake_hidraw(tmp_path, "hidraw3", "0003:000017B5:00000010")
    monkeypatch.setattr(probe, "SYS_HIDRAW", tmp_path)
    assert list(probe.hidraw_nodes()) == [board]


def test_overview_with_unreadable_sysfs(tmp_path, monkeypatch, capsys):
    dev = tmp_path / "1-2"
    (dev / "1-2:1.0" / "ep_81").mkdir(parents=True)
    (dev / "idVendor").write_text("17b5\n")
    (dev / "idProduct").write_text("0010\n")
    # bInterfaceClass and wMaxPacketSize are missing: read_text returns "?"
    monkeypatch.setattr(probe, "SYS_USB", tmp_path)
    monkeypatch.setattr(probe, "SYS_HIDRAW", tmp_path / "none")
    assert probe.main([]) == 0
    out = capsys.readouterr().out
    assert "USB device 1-2" in out
    assert "class 0x00" in out
    assert "max 0 bytes" in out


def test_read_without_board(tmp_path, monkeypatch, capsys):
    monkeypatch.setattr(probe, "SYS_HIDRAW", tmp_path)
    assert probe.main(["--read", "0.1"]) == 2
    assert "No hidraw node" in capsys.readouterr().out


def test_read_without_permission(tmp_path, monkeypatch, capsys):
    monkeypatch.setattr(probe, "hidraw_nodes", lambda: [tmp_path / "hidraw7"])

    def denied(*_args):
        raise PermissionError(errno.EACCES, "Permission denied")

    monkeypatch.setattr(probe.os, "open", denied)
    assert probe.main(["--read", "0.1"]) == 3
    assert "grant-access.sh" in capsys.readouterr().out


def test_read_unplugged(tmp_path, monkeypatch, capsys):
    r, w = os.pipe()
    os.write(w, bytes(64))
    monkeypatch.setattr(probe, "hidraw_nodes", lambda: [tmp_path / "hidraw7"])
    monkeypatch.setattr(probe.os, "open", lambda *_args: r)

    def gone(*_args):
        raise OSError(errno.ENODEV, "No such device")

    monkeypatch.setattr(probe.os, "read", gone)
    try:
        assert probe.main(["--read", "2"]) == 2
    finally:
        os.close(w)
    assert "unplugged" in capsys.readouterr().out


def test_read_no_data_hint(tmp_path, monkeypatch, capsys):
    r, w = os.pipe()
    monkeypatch.setattr(probe, "hidraw_nodes", lambda: [tmp_path / "hidraw7"])
    monkeypatch.setattr(probe.os, "open", lambda *_args: r)
    try:
        assert probe.main(["--read", "0.6"]) == 4
    finally:
        os.close(w)
    out = capsys.readouterr().out
    assert "start command" in out and "waits" not in out


def test_read_saves_csv(tmp_path, monkeypatch, capsys):
    r, w = os.pipe()
    report = bytes(range(64))
    os.write(w, report)
    monkeypatch.setattr(probe, "hidraw_nodes", lambda: [tmp_path / "hidraw7"])
    monkeypatch.setattr(probe.os, "open", lambda *_args: r)
    out = tmp_path / "rec.csv"
    try:
        assert probe.main(["--read", "0.6", "--csv", str(out)]) == 0
    finally:
        os.close(w)
    row = out.read_text().splitlines()[0].split(",")
    assert row[1] == "64" and [int(x) for x in row[2:]] == list(report)
