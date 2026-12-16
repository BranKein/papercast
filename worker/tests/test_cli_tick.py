import json
import os
import signal
import subprocess
import sys
import threading
import time
from contextlib import closing
from datetime import UTC, datetime, timedelta

import pytest
from test_fetcher import PDF, TEXT
from test_stage_review import BAD, LOW, VALID
from test_stage_script import EDITOR, WRITER, draft, encode

from papercast import cli, db, lock, paths, queue
from papercast.cli import main
from papercast.engines.fake import FakeEngine


def configure(home, engine="fake"):
    home.mkdir(parents=True, exist_ok=True)
    stages = {"review": engine, "script_writer": "fake", "script_editor": "fake"}
    paths.config_path(home).write_text(
        "".join(
            f'[engines.{stage}]\nengine = "{name}"\nfallback = ""\nmodel = "test"\n'
            for stage, name in stages.items()
        ),
        encoding="utf-8",
    )


@pytest.fixture
def fake(home, monkeypatch):
    configure(home)
    answer = encode(draft())
    engine = FakeEngine({"review": VALID, WRITER: answer, EDITOR: answer})
    runtime = {
        "installed": lambda _: True,
        "read_usage": lambda _: None,
        "get_engine": lambda _: engine,
    }
    monkeypatch.setattr(cli, "_runtime", lambda: runtime)
    monkeypatch.delenv("ANTHROPIC_API_KEY", raising=False)
    return engine, runtime


def add_paper(home, name="a", *, target="review"):
    pdf = home / f"paper-{name}.pdf"
    pdf.write_bytes(PDF + name.encode())
    with closing(db.connect(paths.db_path(home))) as connection:
        item, _ = queue.add(
            connection, home, str(pdf), target=target, tier=1, note=None
        )
    (paths.library_dir(home) / item["id"] / "paper.txt").write_text(
        TEXT, encoding="utf-8"
    )
    return item["id"]


def runs(home):
    with closing(db.connect(paths.db_path(home))) as connection:
        return [dict(row) for row in connection.execute("SELECT * FROM runs")]


def stage_state(home, item, stage):
    with closing(db.connect(paths.db_path(home))) as connection:
        row = queue.get_row(connection, item)
    return json.loads(row["stages"])[stage]["state"]


def lines(capsys):
    out, _ = capsys.readouterr()
    return [json.loads(line) for line in out.splitlines()]


def test_tick_events_and_run_record(home, fake, capsys):
    item = add_paper(home)

    assert main(["tick", "--events", "jsonl", "--trigger", "agent"]) == 0

    emitted = lines(capsys)
    assert [event["event"] for event in emitted] == [
        "started",
        "item",
        "stage",
        "stage",
        "item",
        "finished",
    ]
    assert {(event["v"], event["run_id"]) for event in emitted} == {
        (1, emitted[0]["run_id"])
    }
    assert all("ts" in event for event in emitted)
    assert emitted[0]["trigger"] == "agent"
    assert emitted[0]["mode"] == "tick"
    assert emitted[0]["pid"] == os.getpid()
    assert emitted[-1]["exit_code"] == 0
    assert emitted[-1]["summary"]["stages_done"] == 1
    [row] = runs(home)
    assert row["run_id"] == emitted[0]["run_id"]
    assert (row["trigger"], row["mode"], row["exit_code"]) == ("agent", "tick", 0)
    assert row["finished_at"] is not None
    assert json.loads(row["result_json"]) == emitted[-1]["summary"]
    assert stage_state(home, item, "review") == "done"
    assert lock.read_holder(paths.lock_path(home)) is None
    logged = (paths.logs_dir(home) / "papercast.jsonl").read_text(encoding="utf-8")
    assert [json.loads(line) for line in logged.splitlines()][-1]["event"] == "finished"


def test_tick_json_envelope_and_max_items(home, fake, capsys):
    first = add_paper(home, "a")
    add_paper(home, "b")

    assert main(["--json", "tick"]) == 0

    envelope = json.loads(capsys.readouterr().out)
    assert envelope["ok"] is True
    data = envelope["data"]
    assert set(data) == {"run_id", "exit_code", "summary", "items", "stopped"}
    assert data["items"] == [
        {"item": first, "stages_done": ["review"], "status": "ready"}
    ]
    assert data["stopped"] is None

    assert main(["--json", "tick", "--max-items", "5"]) == 0
    assert len(json.loads(capsys.readouterr().out)["data"]["items"]) == 1
    assert main(["--json", "tick", "--max-items", "0"]) == 0
    assert json.loads(capsys.readouterr().out)["data"]["items"] == []


@pytest.mark.parametrize("mode", ["tick", "run"])
def test_run_resets_stale_stages_before_selecting_items(home, fake, capsys, mode):
    item = add_paper(home)
    stale = add_paper(home, "stale")
    with closing(db.connect(paths.db_path(home))) as connection:
        queue.set_stage_result(connection, item, "review", state="running")
        queue.set_stage_result(connection, stale, "audio", state="running")

    args = [] if mode == "tick" else ["--item", item, "--until", "review"]
    assert main(["--json", mode, *args]) == 0
    capsys.readouterr()
    assert stage_state(home, item, "review") == "done"
    assert stage_state(home, stale, "audio") == "pending"


def test_tick_backfills_completed_episode(fake, capsys, rendered_episode):
    timings = rendered_episode() / "timings.json"
    original = timings.read_bytes()
    timings.unlink()

    assert main(["tick", "--json"]) == 0
    assert lines(capsys)[0]["data"]["items"] == []
    assert timings.read_bytes() == original


def test_tick_logs_unexpected_backfill_error_and_runs(home, fake, monkeypatch, capsys):
    item = add_paper(home)

    def broken_backfill(connection, root):
        raise RuntimeError("unexpected backfill failure")

    monkeypatch.setattr(cli.runner, "backfill_timings", broken_backfill)

    assert main(["tick", "--json"]) == 0
    assert lines(capsys)[0]["data"]["items"][0]["item"] == item
    logged = (paths.logs_dir(home) / "papercast.jsonl").read_text(encoding="utf-8")
    entries = [json.loads(line) for line in logged.splitlines()]
    [failure] = [entry for entry in entries if entry["event"] == "exception"]
    assert failure["code"] == "timings_backfill"
    assert "unexpected backfill failure" in failure["traceback"]


def test_human_output(home, fake, capsys):
    add_paper(home)
    assert main(["tick"]) == 0
    out, _ = capsys.readouterr()
    assert out.startswith("Run ")
    assert len(out.splitlines()) == 1


@pytest.mark.parametrize("until", [[], ["--until", "script"]])
def test_run_uses_saved_target_unless_overridden(home, fake, capsys, until):
    item = add_paper(home)

    assert main(["--json", "run", "--item", item, *until]) == 0

    data = json.loads(capsys.readouterr().out)["data"]
    completed = ["review", "script"] if until else ["review"]
    assert data["items"] == [
        {"item": item, "stages_done": completed, "status": "ready"}
    ]
    with closing(db.connect(paths.db_path(home))) as connection:
        assert queue.get_row(connection, item)["target"] == "review"
    assert stage_state(home, item, "audio") == "pending"
    assert runs(home)[0]["mode"] == "run"


def test_usage_errors_and_missing_item(home, fake, capsys):
    item = add_paper(home)
    assert main(["--json", "run", "--item", item, "--until", "nope"]) == 2
    assert json.loads(capsys.readouterr().out)["error"]["code"] == "usage"
    assert main(["--json", "tick", "--trigger", "cron"]) == 2
    assert main(["--json", "tick", "--events", "jsonl"]) == 2
    capsys.readouterr()
    assert main(["--json", "run", "--item", "missing", "--until", "fetch"]) == 3
    assert json.loads(capsys.readouterr().out)["error"]["code"] == "not_found"
    assert runs(home) == []


def test_if_due_skips_recent_start_and_runs_after_the_interval(home, fake, capsys):
    add_paper(home)
    with closing(db.connect(paths.db_path(home))) as connection, connection:
        connection.execute(
            "INSERT INTO runs (run_id, started_at, trigger, mode) VALUES (?, ?, ?, ?)",
            (
                "recent",
                (datetime.now(UTC) - timedelta(hours=5)).isoformat(),
                "launchd",
                "tick",
            ),
        )

    assert main(["--json", "tick", "--if-due"]) == 0
    assert json.loads(capsys.readouterr().out)["data"] == {"skipped": "not_due"}
    assert [row["run_id"] for row in runs(home)] == ["recent"]
    assert not fake[0].calls

    with closing(db.connect(paths.db_path(home))) as connection, connection:
        connection.execute(
            "UPDATE runs SET started_at = ?",
            ((datetime.now(UTC) - timedelta(hours=7)).isoformat(),),
        )
    assert main(["--json", "tick", "--if-due"]) == 0
    assert "run_id" in json.loads(capsys.readouterr().out)["data"]
    assert len(runs(home)) == 2


def test_busy_when_locked(home, fake, capsys):
    add_paper(home)
    holder = {
        "pid": os.getpid(),
        "run_id": "other",
        "trigger": "app",
        "started_at": "2026-12-06T09:00:00Z",
    }
    with lock.acquire(paths.lock_path(home), holder):
        assert main(["--json", "tick"]) == 4
    assert json.loads(capsys.readouterr().out)["error"]["code"] == "busy"
    assert runs(home) == []


def test_low_usage_stops_with_one_event(home, fake, monkeypatch, capsys):
    configure(home, "claude")
    item = add_paper(home)
    add_paper(home, "b")
    _, runtime = fake
    runtime["read_usage"] = lambda _: LOW

    assert main(["tick", "--events", "jsonl", "--max-items", "2"]) == 5

    emitted = lines(capsys)
    stopped = [event for event in emitted if event["event"] == "stopped"]
    assert len(stopped) == 1
    assert stopped[0]["reason"] == "usage_low"
    assert emitted[-1]["event"] == "finished"
    assert emitted[-1]["exit_code"] == 5
    assert stage_state(home, item, "review") == "pending"
    assert runs(home)[0]["exit_code"] == 5

    assert main(["--json", "run", "--item", item, "--until", "review"]) == 5
    envelope = json.loads(capsys.readouterr().out)
    assert envelope["error"]["code"] == "stopped"
    assert envelope["data"]["stopped"]["reason"] == "usage_low"


def test_failed_stage_is_partial(home, fake, capsys):
    item = add_paper(home)
    fake[1]["get_engine"] = lambda _: FakeEngine({"review": BAD})

    assert main(["--json", "run", "--item", item, "--until", "review"]) == 6

    envelope = json.loads(capsys.readouterr().out)
    assert envelope["error"]["code"] == "partial"
    assert envelope["data"]["exit_code"] == 6
    assert BAD not in json.dumps(envelope)


def test_missing_pdf_needs_input(home, fake, capsys):
    item = add_paper(home)
    with closing(db.connect(paths.db_path(home))) as connection:
        queue.set_stage_result(
            connection, item, "fetch", state="failed", error="pdf_required"
        )

    assert main(["--json", "run", "--item", item, "--until", "review"]) == 7

    assert json.loads(capsys.readouterr().out)["error"]["code"] == "needs_input"


def test_api_key_warning_never_prints_the_value(home, fake, monkeypatch, capsys):
    monkeypatch.setenv("ANTHROPIC_API_KEY", "secret-test-value")

    assert main(["tick", "--events", "jsonl"]) == 0

    out, _ = capsys.readouterr()
    warnings = [json.loads(line) for line in out.splitlines()]
    warnings = [event for event in warnings if event["event"] == "warning"]
    assert [event["code"] for event in warnings] == ["anthropic_api_key_set"]
    assert "secret-test-value" not in out


def test_sigterm_kills_the_engine_and_leaves_the_stage_pending(
    home, monkeypatch, tmp_path, capsys
):
    configure(home, "claude")
    item = add_paper(home)
    monkeypatch.delenv("ANTHROPIC_API_KEY", raising=False)
    monkeypatch.setattr(
        cli,
        "_runtime",
        lambda: {"installed": lambda _: True, "read_usage": lambda _: None},
    )
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir()
    pid_file = tmp_path / "engine.pid"
    claude = bin_dir / "claude"
    claude.write_text(f"#!/bin/sh\necho $$ > {pid_file}\nexec sleep 60\n")
    claude.chmod(0o700)
    monkeypatch.setenv("PATH", f"{bin_dir}{os.pathsep}{os.environ['PATH']}")

    def terminate():
        deadline = time.monotonic() + 10
        while not pid_file.exists() and time.monotonic() < deadline:
            time.sleep(0.05)
        time.sleep(0.2)
        os.kill(os.getpid(), signal.SIGTERM)

    thread = threading.Thread(target=terminate)
    thread.start()
    started = time.monotonic()
    code = main(["tick", "--events", "jsonl"])
    thread.join()

    assert code == 0
    assert time.monotonic() - started < 8
    emitted = lines(capsys)
    assert emitted[-1]["event"] == "finished"
    assert emitted[-1]["summary"]["stopped"] == "user"
    assert stage_state(home, item, "review") == "pending"
    assert runs(home)[0]["exit_code"] == 0
    with pytest.raises(ProcessLookupError):
        os.kill(int(pid_file.read_text()), 0)
    assert list(paths.jobs_dir(home).iterdir()) == []
    assert signal.getsignal(signal.SIGTERM) is signal.SIG_DFL


HOLDER = """
import signal, sys, time
from pathlib import Path
from papercast import lock
if sys.argv[2] == "ignore":
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
info = {"pid": __import__("os").getpid(), "run_id": "x", "trigger": "app", "started_at": "t"}
with lock.acquire(Path(sys.argv[1]), info):
    print("ready", flush=True)
    time.sleep(60)
"""


def hold(home, mode):
    process = subprocess.Popen(
        [sys.executable, "-c", HOLDER, str(paths.lock_path(home)), mode],
        stdout=subprocess.PIPE,
        text=True,
    )
    assert process.stdout.readline().strip() == "ready"
    return process


def test_stop_terminates_the_lock_holder(home, capsys):
    assert main(["--json", "stop"]) == 0
    assert json.loads(capsys.readouterr().out)["data"] == {"stopped": False}

    configure(home)
    item = add_paper(home)
    with closing(db.connect(paths.db_path(home))) as connection:
        queue.set_stage_result(connection, item, "review", state="running")
    process = hold(home, "default")
    try:
        assert main(["--json", "stop"]) == 0
        data = json.loads(capsys.readouterr().out)["data"]
        assert data == {"stopped": True, "pid": process.pid, "killed": False}
        assert process.wait(5) == -signal.SIGTERM
        assert stage_state(home, item, "review") == "pending"
    finally:
        process.kill()
        process.wait()


def test_stop_kills_after_the_grace_period(home, capsys):
    configure(home)
    item = add_paper(home)
    with closing(db.connect(paths.db_path(home))) as connection:
        queue.set_stage_result(connection, item, "audio", state="running")
    process = hold(home, "ignore")
    try:
        assert main(["--json", "stop", "--grace", "0.3"]) == 0
        data = json.loads(capsys.readouterr().out)["data"]
        assert data == {"stopped": True, "pid": process.pid, "killed": True}
        assert process.wait(5) == -signal.SIGKILL
        assert stage_state(home, item, "audio") == "pending"
    finally:
        process.kill()
        process.wait()


def test_stop_does_not_create_a_database(home, capsys):
    process = hold(home, "default")
    try:
        assert main(["--json", "stop"]) == 0
        assert json.loads(capsys.readouterr().out)["data"]["stopped"] is True
        assert not paths.db_path(home).exists()
    finally:
        process.kill()
        process.wait()


def test_stop_skips_reset_if_a_new_worker_holds_the_lock(home, monkeypatch, capsys):
    configure(home)
    item = add_paper(home)
    with closing(db.connect(paths.db_path(home))) as connection:
        queue.set_stage_result(connection, item, "review", state="running")
    process = hold(home, "default")

    def busy(*args):
        raise lock.Busy("Another worker is running")

    monkeypatch.setattr(lock, "acquire", busy)
    try:
        assert main(["--json", "stop"]) == 0
        assert json.loads(capsys.readouterr().out)["data"]["stopped"] is True
        assert stage_state(home, item, "review") == "running"
    finally:
        process.kill()
        process.wait()


def test_cli_process_runs_an_empty_tick(home):
    result = subprocess.run(
        [sys.executable, "-m", "papercast.cli", "tick", "--events", "jsonl"],
        check=False,
        env={**os.environ, "PAPERCAST_HOME": str(home)},
        capture_output=True,
        text=True,
        timeout=30,
    )
    assert result.returncode == 0
    emitted = [json.loads(line) for line in result.stdout.splitlines()]
    assert [event["event"] for event in emitted] == ["started", "finished"]


def test_tick_picks_ready_episode_after_remake(home, fake, invoke):
    item_id = add_paper(home)
    with closing(db.connect(paths.db_path(home))) as connection:
        for stage in queue.STAGES:
            queue.set_stage_result(connection, item_id, stage, state="done")

    assert invoke("tick")["items"] == []
    assert (
        invoke("remake", item_id, "--from", "review")["item"]["status"] == "in_progress"
    )
    assert invoke("tick")["items"] == [
        {"item": item_id, "stages_done": ["review"], "status": "ready"}
    ]
    assert stage_state(home, item_id, "script") == "pending"
    assert stage_state(home, item_id, "audio") == "pending"
