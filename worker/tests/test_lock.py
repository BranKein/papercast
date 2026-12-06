import fcntl
import json
import os
import select
import subprocess
import sys

import pytest

from papercast.lock import Busy, acquire, read_holder
from papercast.paths import lock_path


@pytest.fixture
def holder():
    return {
        "pid": os.getpid(),
        "run_id": "run-1",
        "trigger": "manual",
        "started_at": "2026-12-06T09:00:00Z",
    }


def test_same_process_cannot_acquire_twice(home, holder):
    path = lock_path(home)
    assert read_holder(path) is None
    with acquire(path, holder):
        assert read_holder(path) == holder
        with pytest.raises(Busy), acquire(path, holder):
            pytest.fail("The second acquire took the lock")
        assert read_holder(path) == holder
    assert json.loads(path.read_text(encoding="utf-8")) == holder
    assert read_holder(path) is None


def test_concurrent_readers_ignore_stale_metadata(home, holder):
    path = lock_path(home)
    with acquire(path, holder):
        pass

    with path.open(encoding="utf-8") as reader:
        fcntl.flock(reader, fcntl.LOCK_SH | fcntl.LOCK_NB)
        assert read_holder(path) is None


def test_cannot_acquire_lock_held_by_subprocess(home, holder):
    path = lock_path(home)
    child = """
import json
import os
import sys
from pathlib import Path
from papercast.lock import acquire

holder = json.loads(sys.argv[2])
holder["pid"] = os.getpid()
with acquire(Path(sys.argv[1]), holder):
    print("ready", flush=True)
    sys.stdin.read()
"""
    with subprocess.Popen(
        [sys.executable, "-c", child, str(path), json.dumps(holder)],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        text=True,
    ) as process:
        try:
            assert select.select([process.stdout], [], [], 5)[0]
            assert process.stdout.readline() == "ready\n"
            assert read_holder(path) == {**holder, "pid": process.pid}
            with pytest.raises(Busy), acquire(path, holder):
                pytest.fail("The parent took the lock")
        finally:
            process.stdin.close()
            process.wait(timeout=5)

    assert process.returncode == 0
    assert read_holder(path) is None
    with acquire(path, holder):
        assert read_holder(path) == holder
