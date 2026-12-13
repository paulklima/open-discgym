"""Tests for tools/system/system-config.sh in a fake system root (no sudo, no udev hooks)."""

import os
import subprocess
from pathlib import Path

PROJECT = Path(__file__).resolve().parent.parent
SCRIPT = PROJECT / "tools" / "system" / "system-config.sh"
RULE = "etc/udev/rules.d/70-mft-challenge-disc.rules"


def run(root, *args):
    env = dict(os.environ, SYSTEM_ROOT=str(root), SUDO="", HOOKS="0")
    return subprocess.run([str(SCRIPT), *args], env=env, capture_output=True, text=True)


def test_install_status_uninstall(tmp_path):
    assert "not installed" in run(tmp_path, "status").stdout
    r = run(tmp_path, "install")
    assert r.returncode == 0, r.stderr
    assert (tmp_path / RULE).read_bytes() == (PROJECT / "70-mft-challenge-disc.rules").read_bytes()
    assert "up to date" in run(tmp_path, "status").stdout
    assert "already up to date" in run(tmp_path, "install").stdout
    (tmp_path / RULE).write_text("# changed by hand\n")
    assert "DIFFERS" in run(tmp_path, "status").stdout
    run(tmp_path, "install")
    assert "up to date" in run(tmp_path, "status").stdout
    assert run(tmp_path, "uninstall").returncode == 0
    assert not (tmp_path / RULE).exists()


def test_dry_run_changes_nothing(tmp_path):
    r = run(tmp_path, "install", "--dry-run")
    assert r.returncode == 0 and "install -D -m 0644" in r.stdout
    assert not (tmp_path / RULE).exists()


def test_usage(tmp_path):
    r = run(tmp_path)
    assert r.returncode == 64 and "status" in r.stdout
