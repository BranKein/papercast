import json
from contextlib import closing
from threading import Barrier

import pytest

from papercast import __version__, db, lock, paths
from papercast.cli import main
from papercast.engines import usage


@pytest.fixture
def installed_engines(monkeypatch):
    installed = {}
    monkeypatch.setattr("papercast.cli.shutil.which", installed.get)
    return installed


def test_status_on_fresh_home(home, tmp_path, monkeypatch, capsys):
    def fake_read(engine):
        pytest.fail(f"Unexpected usage read for {engine}")

    monkeypatch.setattr(usage, "read", fake_read)
    monkeypatch.delenv("ANTHROPIC_API_KEY", raising=False)
    monkeypatch.setenv("PATH", str(tmp_path))
    executable = tmp_path / "codex"
    executable.write_text("#!/bin/sh\nexit 99\n", encoding="utf-8")
    executable.chmod(0o700)

    assert main(["--home", str(home), "--json", "status"]) == 0
    out, err = capsys.readouterr()
    assert err == ""
    assert len(out.splitlines()) == 1
    assert json.loads(out) == {
        "v": 1,
        "ok": True,
        "data": {
            "home": str(home),
            "worker_version": __version__,
            "running": None,
            "queue": {
                "queued": 0,
                "in_progress": 0,
                "ready": 0,
                "blocked": 0,
                "failed": 0,
            },
            "last_run": None,
            "next_run_due_at": None,
            "engines": {
                "claude": {
                    "installed": False,
                    "path": None,
                    "remaining": None,
                    "logged_in": None,
                    "min_remaining_pct": 15,
                    "available": False,
                },
                "codex": {
                    "installed": True,
                    "path": str(executable),
                    "remaining": None,
                    "logged_in": None,
                    "min_remaining_pct": 15,
                    "available": True,
                },
            },
            "warnings": [],
        },
    }
    assert paths.db_path(home).is_file()


@pytest.mark.parametrize(
    ("claude_windows", "limit_reached", "claude_remaining", "available"),
    [
        ((93, 75), False, {"five_hour_pct": 93, "weekly_pct": 75}, True),
        ((15, None), False, {"five_hour_pct": 15, "weekly_pct": None}, True),
        ((93, 14), False, {"five_hour_pct": 93, "weekly_pct": 14}, False),
        ((93, 75), True, {"five_hour_pct": 93, "weekly_pct": 75}, False),
        (None, False, None, True),
    ],
)
def test_status_with_usage(
    home,
    monkeypatch,
    capsys,
    installed_engines,
    claude_windows,
    limit_reached,
    claude_remaining,
    available,
):
    installed_engines.update(claude="/bin/claude", codex="/bin/codex")
    started = Barrier(2, timeout=5)

    def fake_read(engine):
        started.wait()
        if engine == "codex":
            return usage.Usage((usage.Window("7d", 84, None),), False)
        if claude_windows is None:
            return None
        windows = tuple(
            usage.Window(name, pct, None)
            for name, pct in zip(("5h", "7d"), claude_windows, strict=True)
            if pct is not None
        )
        return usage.Usage(windows, limit_reached)

    monkeypatch.setattr(usage, "read", fake_read)
    monkeypatch.setattr(usage, "logged_in", lambda engine: engine == "claude")
    assert main(["status", "--usage", "--json"]) == 0
    out, err = capsys.readouterr()
    assert err == ""
    assert json.loads(out)["data"]["engines"] == {
        "claude": {
            "installed": True,
            "path": "/bin/claude",
            "remaining": claude_remaining,
            "logged_in": True,
            "min_remaining_pct": 15,
            "available": available,
        },
        "codex": {
            "installed": True,
            "path": "/bin/codex",
            "remaining": {"five_hour_pct": None, "weekly_pct": 84},
            "logged_in": False,
            "min_remaining_pct": 15,
            "available": True,
        },
    }


def test_status_usage_skips_uninstalled_engine(
    home, monkeypatch, capsys, installed_engines
):
    installed_engines["claude"] = "/bin/claude"
    calls = []

    def fake_read(engine):
        calls.append(engine)
        return usage.Usage(
            (usage.Window("5h", 93, None), usage.Window("7d", 75, None)), False
        )

    monkeypatch.setattr(usage, "read", fake_read)
    monkeypatch.setattr(usage, "logged_in", lambda engine: True)
    assert main(["status", "--usage", "--json"]) == 0
    out, _ = capsys.readouterr()
    assert json.loads(out)["data"]["engines"]["codex"] == {
        "installed": False,
        "path": None,
        "remaining": None,
        "logged_in": None,
        "min_remaining_pct": 15,
        "available": False,
    }

    assert main(["status", "--usage"]) == 0
    out, err = capsys.readouterr()
    assert "claude: 5h 93% · 7d 75%" in out
    assert "codex:" not in out
    assert err == ""
    assert calls == ["claude", "claude"]


def test_status_reports_holder_items_latest_run_and_warnings(home, monkeypatch, capsys):
    monkeypatch.setenv("ANTHROPIC_API_KEY", "test-value")
    with closing(db.connect(paths.db_path(home))) as connection, connection:
        connection.execute(
            """
            INSERT INTO items (
                id, source_kind, source_ref, target, tier, position, stages, created_at, updated_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
            """,
            (
                "one",
                "arxiv",
                "1234.5678",
                "review",
                1,
                1.0,
                "{}",
                "2026-12-06T08:00:00Z",
                "2026-12-06T08:00:00Z",
            ),
        )
        connection.executemany(
            """
            INSERT INTO runs (run_id, started_at, finished_at, trigger, mode, exit_code)
            VALUES (?, ?, ?, ?, ?, ?)
            """,
            [
                ("latest", "2026-12-06T09:00:00Z", None, "launchd", "tick", None),
                (
                    "old",
                    "2026-12-06T08:00:00Z",
                    "2026-12-06T08:10:00Z",
                    "manual",
                    "run",
                    0,
                ),
            ],
        )
    paths.config_path(home).write_text(
        "tick_interval_hours = 3\nextra = true\n", encoding="utf-8"
    )
    holder = {
        "pid": 4242,
        "run_id": "latest",
        "trigger": "launchd",
        "started_at": "2026-12-06T09:00:00Z",
    }
    with lock.acquire(paths.lock_path(home), holder):
        assert main(["status", "--json"]) == 0
    out, err = capsys.readouterr()
    assert err == ""
    assert "test-value" not in out
    data = json.loads(out)["data"]
    assert data["running"] == {**holder, "item": None, "stage": None}
    assert data["queue"]["queued"] == 1
    assert data["last_run"] == {
        "run_id": "latest",
        "finished_at": None,
        "exit_code": None,
        "trigger": "launchd",
    }
    assert data["next_run_due_at"] == "2026-12-06T12:00:00Z"
    assert data["warnings"] == [
        "Unknown config key: 'extra'",
        "ANTHROPIC_API_KEY is set in the environment",
    ]


def test_status_human_output(home, capsys):
    assert main(["status", "--home", str(home)]) == 0
    out, err = capsys.readouterr()
    assert out.startswith(f"Papercast {__version__} | {home}\nIdle\n")
    assert err == ""


@pytest.mark.parametrize(
    "argv",
    [["--json", "unknown"], ["status", "--json", "--bogus"], ["--json", "--home"]],
)
def test_usage_error_json(argv, capsys):
    assert main(argv) == 2
    out, err = capsys.readouterr()
    payload = json.loads(out)
    assert payload["v"] == 1
    assert payload["ok"] is False
    assert payload["error"]["code"] == "usage"
    assert payload["error"]["message"]
    assert err == ""


def test_usage_error_plain_text(capsys):
    assert main(["--bogus"]) == 2
    out, err = capsys.readouterr()
    assert out == ""
    assert "usage: papercast-cli" in err


def test_unexpected_error_returns_json_with_traceback_on_stderr(home, capsys):
    home.mkdir()
    paths.config_path(home).write_text("invalid\n", encoding="utf-8")
    assert main(["--json", "status"]) == 1
    out, err = capsys.readouterr()
    assert json.loads(out) == {
        "v": 1,
        "ok": False,
        "error": {"code": "error", "message": "Unexpected error"},
    }
    assert "Traceback" in err
    assert "TOMLDecodeError" in err
