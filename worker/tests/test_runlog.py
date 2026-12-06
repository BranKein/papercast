import io
import json
import stat

import pytest

from papercast import paths, runlog
from papercast.events import STARTED, Emitter


@pytest.fixture
def log(home):
    yield paths.logs_dir(home) / runlog.NAME
    runlog.close()


def records(path):
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]


def test_write_is_a_noop_until_configured(log):
    runlog.write("engine", kind="error")
    assert not log.exists()


def test_records_carry_run_id_and_file_is_private(home, log):
    runlog.configure(home, "run-1")
    runlog.write("engine", item="a", stderr_tail="한글 오류")
    (record,) = records(log)
    assert record | {"ts": None} == {
        "ts": None,
        "run_id": "run-1",
        "event": "engine",
        "item": "a",
        "stderr_tail": "한글 오류",
    }
    assert stat.S_IMODE(log.stat().st_mode) == 0o600


def test_emitter_events_are_mirrored_into_the_log(home, log):
    runlog.configure(home, "run-2")
    Emitter(io.StringIO(), "run-2").emit(STARTED, trigger="manual")
    (record,) = records(log)
    assert (record["event"], record["trigger"]) == ("started", "manual")


def test_old_log_rotates_once_it_is_too_big(home, log, monkeypatch):
    monkeypatch.setattr(runlog, "MAX_BYTES", 10)
    runlog.configure(home, "old")
    runlog.write("engine", pad="x" * 50)
    runlog.configure(home, "new")
    runlog.write("engine")
    assert [r["run_id"] for r in records(log)] == ["new"]
    assert records(log.with_name(runlog.NAME + ".1"))[0]["run_id"] == "old"
