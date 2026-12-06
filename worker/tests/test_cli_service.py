import json
import plistlib
import subprocess
import sys

import pytest

from papercast import paths, service
from papercast.cli import main


@pytest.fixture
def agents(tmp_path, monkeypatch):
    folder = tmp_path / "LaunchAgents"
    monkeypatch.setenv("PAPERCAST_LAUNCH_AGENTS", str(folder))
    monkeypatch.setattr(service.shutil, "which", lambda _: "/bin/papercast-cli")
    return folder


class Calls(list):
    loaded = False
    bootstrap = 0


@pytest.fixture
def calls(monkeypatch):
    seen = Calls()

    def fake(*args):
        seen.append(["launchctl", *args])
        code = 0
        if args[0] == "print":
            code = 0 if seen.loaded else 113
        elif args[0] == "bootstrap":
            code = seen.bootstrap
        return subprocess.CompletedProcess(args, code, "", "boom")

    monkeypatch.setattr(service, "_launchctl", fake)
    return seen


def call(capsys, *argv):
    code = main(["--json", "service", *argv])
    return code, json.loads(capsys.readouterr().out)


def test_dry_run_prints_plist_and_commands_without_side_effects(
    agents, calls, home, capsys
):
    code, out = call(capsys, "install", "--dry-run")
    assert code == 0
    data = out["data"]
    parsed = plistlib.loads(data["plist"].encode())
    assert parsed["Label"] == "com.papercast.tick"
    assert parsed["ProgramArguments"][0] == "/bin/papercast-cli"
    assert parsed["ProgramArguments"][1:3] == ["--home", str(home)]
    assert parsed["ProgramArguments"][3:] == [
        "tick", "--if-due", "--trigger", "launchd", "--events", "jsonl",
    ]  # fmt: skip
    assert parsed["StartInterval"] == 1800
    assert parsed["RunAtLoad"] is True
    assert parsed["StandardOutPath"] == str(paths.logs_dir(home) / "launchd.log")
    assert "ANTHROPIC_API_KEY" not in parsed["EnvironmentVariables"]
    assert data["commands"][1][:2] == ["launchctl", "bootstrap"]
    assert not agents.exists()
    assert calls == []


def test_default_home_is_not_passed(agents, monkeypatch, capsys):
    monkeypatch.delenv("PAPERCAST_HOME", raising=False)
    _, out = call(capsys, "install", "--dry-run")
    args = plistlib.loads(out["data"]["plist"].encode())["ProgramArguments"]
    assert "--home" not in args


def test_interval_hours_is_only_a_warning(agents, home, capsys):
    _, out = call(capsys, "install", "--dry-run", "--interval-hours", "3")
    assert "tick_interval_hours" in out["data"]["warnings"][0]
    assert "3" not in plistlib.loads(out["data"]["plist"].encode())["Label"]


def test_install_writes_plist_and_loads_it(agents, calls, home, capsys):
    code, _ = call(capsys, "install")
    assert code == 0
    assert (agents / "com.papercast.tick.plist").is_file()
    assert [c[1] for c in calls] == ["bootout", "bootstrap"]
    assert calls[1][2].startswith("gui/")
    assert calls[1][3] == str(agents / "com.papercast.tick.plist")
    assert call(capsys, "install")[0] == 0  # idempotent


def test_install_reports_bootstrap_failure(agents, calls, home, capsys):
    calls.bootstrap = 5
    code, out = call(capsys, "install")
    assert code == 1
    assert "boom" in out["error"]["message"]


def test_uninstall_removes_plist_and_is_ok_when_missing(agents, calls, home, capsys):
    call(capsys, "install")
    calls.clear()
    assert call(capsys, "uninstall")[0] == 0
    assert not (agents / "com.papercast.tick.plist").exists()
    assert [c[1] for c in calls] == ["bootout"]
    assert call(capsys, "uninstall")[0] == 0


def test_status_three_states(agents, calls, home, capsys):
    _, out = call(capsys, "status")
    assert (out["data"]["installed"], out["data"]["loaded"]) == (False, False)
    agents.mkdir()
    (agents / "com.papercast.tick.plist").write_bytes(b"x")
    _, out = call(capsys, "status")
    assert (out["data"]["installed"], out["data"]["loaded"]) == (True, False)
    calls.loaded = True
    _, out = call(capsys, "status")
    assert (out["data"]["installed"], out["data"]["loaded"]) == (True, True)


def test_status_rejects_dry_run(agents, calls, home, capsys):
    assert call(capsys, "status", "--dry-run")[0] == 2


def test_missing_executable_is_an_error(agents, calls, home, monkeypatch, capsys):
    monkeypatch.setattr(service.shutil, "which", lambda _: None)
    monkeypatch.setattr(sys, "argv", ["pytest"])
    code, out = call(capsys, "install")
    assert code == 1
    assert "papercast-cli" in out["error"]["message"]
    assert not agents.exists()
