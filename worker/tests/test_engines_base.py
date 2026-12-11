import fcntl
import sys
import threading
from time import monotonic, sleep

import pytest

from papercast.engines import base
from papercast.engines.base import run_cli, scrubbed_env


def run_python(tmp_path, code, *, prompt="", timeout=2, limit=4096):
    return run_cli(
        [sys.executable, "-c", code],
        cwd=tmp_path,
        env=scrubbed_env(),
        stdin_text=prompt,
        timeout_s=timeout,
        max_output_bytes=limit,
    )


def test_prompt_and_output_are_streamed_together(tmp_path):
    prompt = "논문" * 30_000
    result = run_python(
        tmp_path,
        "import sys; print('a' * 100_000); print(len(sys.stdin.read()))",
        prompt=prompt,
        limit=101_000,
    )
    assert result.kind == "ok"
    assert result.text == "a" * 100_000 + "\n60000\n"


def test_timeout_kills_the_group_after_the_leader_exits(tmp_path):
    result = run_python(
        tmp_path,
        """
import fcntl
import os
import time

if os.fork() != 0:
    os._exit(0)
with open("child.lock", "w") as lock:
    fcntl.flock(lock, fcntl.LOCK_EX)
    lock.write("ready")
    lock.flush()
    time.sleep(60)
""",
        timeout=1,
    )

    assert result.kind == "timeout"
    # A killed grandchild can remain a zombie until the OS reaps it.
    with (tmp_path / "child.lock").open() as lock:
        assert lock.read() == "ready"
        deadline = monotonic() + 0.5
        while True:
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                break
            except BlockingIOError:
                assert monotonic() < deadline, "Grandchild still holds the lock"
                sleep(0.01)


def test_cancel_kills_a_running_child_quickly(tmp_path):
    timer = threading.Timer(0.3, base.cancel.set)
    timer.start()
    started = monotonic()
    try:
        result = run_python(tmp_path, "import time; time.sleep(60)", timeout=30)
    finally:
        timer.cancel()
        base.cancel.clear()
    assert result.kind == "cancelled"
    assert monotonic() - started < 5


@pytest.mark.parametrize("fd", [1, 2])
def test_kills_cli_on_excess_output(tmp_path, fd):
    result = run_python(
        tmp_path,
        f"import os, time; os.write({fd}, b'a' * 9); time.sleep(60)",
        limit=8,
    )
    assert result.kind == "output_too_large"
    assert result.exit_code == -9
    assert result.text == ""


def test_output_at_exact_byte_limit(tmp_path):
    result = run_python(tmp_path, "import sys; sys.stdout.write('한글')", limit=6)
    assert result.kind == "ok"
    assert result.text == "한글"


@pytest.mark.parametrize(
    ("stdout", "stderr", "code", "kind"),
    [
        ("", "Usage LIMIT", 1, "limit_reached"),
        ("RATE LIMIT", "", 1, "limit_reached"),
        ("", "Limit Reached", 1, "limit_reached"),
        ("rate limit", "", 0, "ok"),
        ("", "sensitive input echoed by CLI", 1, "error"),
    ],
)
def test_exit_classification(tmp_path, stdout, stderr, code, kind):
    result = run_python(
        tmp_path,
        f"import sys; print({stdout!r}); print({stderr!r}, file=sys.stderr); sys.exit({code})",
    )
    assert result.kind == kind
    assert result.exit_code == code
    if code:
        assert result.text == ""
        assert stderr == "" or stderr not in result.error


def test_missing_executable(tmp_path):
    result = run_cli(
        [str(tmp_path / "missing-cli")],
        cwd=tmp_path,
        env=scrubbed_env(),
        stdin_text="",
        timeout_s=1,
        max_output_bytes=1024,
    )
    assert result.kind == "not_installed"
    assert result.exit_code is None


def test_scrubbed_env_omits_absent_values(monkeypatch):
    monkeypatch.delenv("LANG", raising=False)
    monkeypatch.delenv("USER", raising=False)
    monkeypatch.setenv("ANTHROPIC_API_KEY", "secret")
    monkeypatch.setenv("AWS_SESSION_TOKEN", "secret")
    assert scrubbed_env().keys() == {"PATH", "HOME"}


def test_scrubbed_env_keeps_user_for_the_keychain_login(monkeypatch):
    monkeypatch.setenv("USER", "someone")
    assert scrubbed_env()["USER"] == "someone"


def test_failure_keeps_a_bounded_stderr_tail_without_prompt_or_tokens(tmp_path):
    prompt = "비공개 논문 본문"
    result = run_python(
        tmp_path,
        "import sys; e = sys.stderr;"
        f" e.write('{'x' * 5000}' + {prompt!r} + ' Bearer abc123 real failure'); sys.exit(3)",
        prompt=prompt,
        limit=20_000,
    )
    assert result.kind == "error"
    assert result.stderr_tail.endswith("[prompt omitted] [redacted] real failure")
    assert len(result.stderr_tail) < 2100
    assert prompt not in result.stderr_tail and "abc123" not in result.stderr_tail


def test_stderr_tail_survives_timeouts_and_is_empty_on_success(tmp_path):
    slow = run_python(
        tmp_path,
        "import sys, time; print('boom', file=sys.stderr, flush=True); time.sleep(5)",
        timeout=1,
    )
    assert (slow.kind, slow.stderr_tail) == ("timeout", "boom")
    ok = run_python(tmp_path, "import sys; print('warn', file=sys.stderr)")
    assert (ok.kind, ok.stderr_tail) == ("ok", "")


@pytest.mark.parametrize("exit_code", [0, 1])
def test_stderr_head_keeps_first_4096_bytes(tmp_path, exit_code):
    result = run_python(
        tmp_path,
        f"import sys; sys.stderr.write('head' + 'é' * 2046 + 'tail'); sys.exit({exit_code})",
        limit=8192,
    )
    assert result.stderr_head == "head" + "é" * 2046
    assert not hasattr(result.for_engine("test", ""), "stderr_head")
