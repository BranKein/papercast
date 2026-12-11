import os
import re
import selectors
import signal
import subprocess
import threading
from dataclasses import dataclass
from pathlib import Path
from time import monotonic
from typing import Literal, Protocol

EngineKind = Literal[
    "ok",
    "timeout",
    "output_too_large",
    "limit_reached",
    "not_installed",
    "cancelled",
    "error",
]

# Set by the CLI's SIGTERM handler; run_cli then kills its child's process group.
cancel = threading.Event()
_POLL_S = 0.2


@dataclass(frozen=True)
class EngineRequest:
    stage: str
    prompt: str
    model: str
    workdir: Path
    timeout_s: int
    max_output_bytes: int = 200 * 1024


@dataclass(frozen=True)
class EngineResult:
    ok: bool
    text: str
    exit_code: int | None
    error: str | None
    kind: EngineKind
    engine: str
    model: str
    elapsed_s: float
    stderr_tail: str = ""
    model_used: str = ""


class Engine(Protocol):
    name: str

    def run(self, request: EngineRequest) -> EngineResult: ...


@dataclass(frozen=True)
class CliResult:
    kind: EngineKind
    elapsed_s: float
    text: str = ""
    exit_code: int | None = None
    error: str | None = None
    stderr_tail: str = ""
    stderr_head: str = ""

    def for_engine(self, engine: str, model: str, model_used: str = "") -> EngineResult:
        return EngineResult(
            self.kind == "ok",
            self.text,
            self.exit_code,
            self.error,
            self.kind,
            engine,
            model,
            self.elapsed_s,
            self.stderr_tail,
            model_used,
        )


# USER is needed: without it `claude` cannot find its macOS keychain login ("Not logged in").
def scrubbed_env() -> dict[str, str]:
    return {
        name: os.environ[name]
        for name in ("PATH", "HOME", "LANG", "USER")
        if name in os.environ
    }


class _OutputLimitExceeded(Exception):
    pass


class _Cancelled(Exception):
    pass


_TAIL_CHARS = 2000
LIMIT_PHRASES = ("usage limit", "rate limit", "limit reached")
_SECRET = re.compile(r"(?i)\b(?:bearer\s+\S+|(?:sk|ghp|xox[a-z])[-_][\w-]{16,})")


def _stderr_tail(stderr: bytearray, prompt: str) -> str:
    """Last lines of the CLI's stderr, without the echoed prompt or token-like strings."""
    text = bytes(stderr).decode("utf-8", errors="replace")
    if prompt:
        # `codex exec` echoes the whole prompt (paper text included); logs never keep it.
        text = text.replace(prompt, "[prompt omitted]")
    return _SECRET.sub("[redacted]", text.strip()[-_TAIL_CHARS:])


def _exchange(process, prompt, deadline, max_output_bytes, stdout, stderr):
    with selectors.DefaultSelector() as pipes:
        for stream, buffer in ((process.stdout, stdout), (process.stderr, stderr)):
            pipes.register(stream, selectors.EVENT_READ, buffer)
        if prompt:
            os.set_blocking(process.stdin.fileno(), False)
            pipes.register(process.stdin, selectors.EVENT_WRITE)
        else:
            process.stdin.close()

        while pipes.get_map():
            if cancel.is_set():
                raise _Cancelled
            remaining = deadline - monotonic()
            if remaining <= 0:
                raise TimeoutError
            for key, events in pipes.select(min(remaining, _POLL_S)):
                if events == selectors.EVENT_WRITE:
                    try:
                        written = os.write(key.fd, prompt[:4096])
                    except BlockingIOError:
                        continue
                    except BrokenPipeError:
                        written = len(prompt)
                    prompt = prompt[written:]
                    if not prompt:
                        pipes.unregister(key.fileobj)
                        key.fileobj.close()
                    continue

                remaining_bytes = max_output_bytes - len(stdout) - len(stderr)
                chunk = os.read(key.fd, min(65536, remaining_bytes + 1))
                if len(chunk) > remaining_bytes:
                    raise _OutputLimitExceeded
                if chunk:
                    key.data.extend(chunk)
                else:
                    pipes.unregister(key.fileobj)


def _kill_group(process: subprocess.Popen) -> int:
    try:
        os.killpg(process.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    return process.wait()


def run_cli(
    argv: list[str],
    *,
    cwd: Path,
    env: dict[str, str],
    stdin_text: str,
    timeout_s: int,
    max_output_bytes: int,
) -> CliResult:
    started = monotonic()
    deadline = started + timeout_s

    stdout = bytearray()
    stderr = bytearray()

    def result(kind, *, text="", exit_code=None, error=None):
        tail = "" if kind == "ok" else _stderr_tail(stderr, stdin_text)
        head = stderr[:4096].decode("utf-8", errors="replace")
        return CliResult(
            kind, monotonic() - started, text, exit_code, error, tail, head
        )

    if max_output_bytes < 0:
        return result("error", error="Output limit must be non-negative.")
    try:
        process = subprocess.Popen(
            argv,
            cwd=cwd,
            env=env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            start_new_session=True,
        )
    except FileNotFoundError as exc:
        if exc.filename == os.fspath(cwd):
            return result("error", error="Job directory does not exist.")
        return result("not_installed", error="CLI executable was not found.")
    except OSError:
        return result("error", error="Could not start the CLI.")

    with process:
        try:
            _exchange(
                process,
                memoryview(stdin_text.encode("utf-8")),
                deadline,
                max_output_bytes,
                stdout,
                stderr,
            )
            while True:
                if cancel.is_set():
                    raise _Cancelled
                remaining = deadline - monotonic()
                if remaining <= 0:
                    raise TimeoutError
                try:
                    exit_code = process.wait(timeout=min(remaining, _POLL_S))
                    break
                except subprocess.TimeoutExpired:
                    pass
        except _Cancelled:
            return result(
                "cancelled", exit_code=_kill_group(process), error="CLI was cancelled."
            )
        except (TimeoutError, subprocess.TimeoutExpired):
            return result(
                "timeout", exit_code=_kill_group(process), error="CLI timed out."
            )
        except _OutputLimitExceeded:
            return result(
                "output_too_large",
                exit_code=_kill_group(process),
                error="CLI output exceeded its byte limit.",
            )
        except (OSError, UnicodeError):
            return result(
                "error", exit_code=_kill_group(process), error="CLI I/O failed."
            )
        except BaseException:
            _kill_group(process)
            raise

    text = stdout.decode("utf-8", errors="replace")
    if exit_code == 0:
        return result("ok", text=text, exit_code=exit_code)
    # shortcut: phrase list is a guess, refine after real runs
    normalized_streams = (
        text.lower(),
        stderr.decode("utf-8", errors="replace").lower(),
    )
    if any(
        phrase in stream for stream in normalized_streams for phrase in LIMIT_PHRASES
    ):
        return result(
            "limit_reached", exit_code=exit_code, error="CLI usage limit reached."
        )
    return result("error", exit_code=exit_code, error="CLI exited unsuccessfully.")
