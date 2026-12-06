"""Run papercast-cli as a real subprocess with the fake engine: add, tick, status."""

import json
import os
import signal
import subprocess
import sys

import pytest
from test_cli_tick import configure, stage_state
from test_fetcher import PDF, TEXT
from test_stage_review import VALID
from test_stage_script import EDITOR, WRITER, draft, encode

from papercast import paths


@pytest.fixture
def env(home, tmp_path, monkeypatch):
    configure(home)
    answers = tmp_path / "answers.json"
    answer = encode(draft())
    answers.write_text(
        json.dumps({"review": VALID, WRITER: answer, EDITOR: answer}),
        encoding="utf-8",
    )
    monkeypatch.delenv("ANTHROPIC_API_KEY", raising=False)
    return {**os.environ, "PAPERCAST_FAKE_ANSWERS": str(answers)}


def cli(env, *args, **kwargs):
    return subprocess.Popen(
        [sys.executable, "-m", "papercast.cli", *args],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        **kwargs,
    )


def run(env, *args):
    process = cli(env, *args)
    out, err = process.communicate(timeout=60)
    return process.returncode, out, err


def add_paper(home, env, tmp_path):
    pdf = tmp_path / "paper.pdf"
    pdf.write_bytes(PDF)
    code, out, _ = run(env, "--json", "add", str(pdf), "--target", "script")
    assert code == 0
    item = json.loads(out)["data"]["items"][0]["id"]
    # Extracted text stands in for pdftotext, which CI may not have.
    (paths.library_dir(home) / item / "paper.txt").write_text(TEXT, encoding="utf-8")
    return item


def parse(out):
    return [json.loads(line) for line in out.splitlines()]


def test_tick_runs_an_item_to_its_target_then_skips_it(home, env, tmp_path):
    item = add_paper(home, env, tmp_path)

    code, out, err = run(env, "tick", "--events", "jsonl")

    assert (code, err) == (0, "")
    emitted = parse(out)
    assert all({"v", "ts", "run_id"} <= set(event) for event in emitted)
    assert len({event["run_id"] for event in emitted}) == 1
    assert emitted[0]["event"] == "started"
    assert emitted[-1]["event"] == "finished"
    assert emitted[-1]["exit_code"] == 0
    assert emitted[-1]["summary"]["stages_done"] == 2
    done = [
        e["stage"] for e in emitted if e["event"] == "stage" and e["state"] == "done"
    ]
    assert done == ["review", "script"]
    assert stage_state(home, item, "review") == "done"
    assert stage_state(home, item, "script") == "done"
    assert (paths.library_dir(home) / item / "script.json").is_file()

    code, out, _ = run(env, "--json", "show", item)
    assert json.loads(out)["data"]["item"]["status"] == "ready"

    code, out, err = run(env, "tick", "--events", "jsonl")

    assert (code, err) == (0, "")
    assert [event["event"] for event in parse(out)] == ["started", "finished"]


def test_if_due_skips_right_after_a_run(home, env, tmp_path):
    add_paper(home, env, tmp_path)
    assert run(env, "tick")[0] == 0

    code, out, err = run(env, "tick", "--if-due", "--events", "jsonl")

    assert (code, err) == (0, "")
    assert parse(out) == [{"v": 1, "ok": True, "data": {"skipped": "not_due"}}]


def slow_tick(home, env):
    process = cli({**env, "PAPERCAST_FAKE_WAIT_S": "30"}, "tick", "--events", "jsonl")
    for line in process.stdout:
        event = json.loads(line)
        if event["event"] == "stage" and event["state"] == "running":
            return process
    raise AssertionError(process.stderr.read())


def test_second_tick_is_busy_while_one_runs(home, env, tmp_path):
    add_paper(home, env, tmp_path)
    process = slow_tick(home, env)
    try:
        code, out, _ = run(env, "--json", "tick")
        assert code == 4
        assert json.loads(out)["error"]["code"] == "busy"
        _, out, _ = run(env, "--json", "status")
        assert json.loads(out)["data"]["running"]["pid"] == process.pid
    finally:
        process.kill()
        process.communicate()


def test_sigterm_stops_cleanly_and_puts_the_stage_back(home, env, tmp_path):
    item = add_paper(home, env, tmp_path)
    process = slow_tick(home, env)

    process.send_signal(signal.SIGTERM)
    out, _ = process.communicate(timeout=10)

    assert process.returncode == 0
    finished = parse(out)[-1]
    assert finished["event"] == "finished"
    assert finished["summary"]["stopped"] == "user"
    assert stage_state(home, item, "review") == "pending"
    assert list(paths.jobs_dir(home).iterdir()) == []

    code, out, _ = run(env, "--json", "tick")
    assert code == 0
    assert json.loads(out)["data"]["items"][0]["status"] == "ready"
