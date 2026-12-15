import json
import os
import selectors
import subprocess
from dataclasses import dataclass
from datetime import UTC, datetime
from http.client import HTTPException
from math import isfinite
from time import monotonic
from urllib import request

from .base import scrubbed_env

_TIMEOUT = 20


@dataclass(frozen=True)
class Window:
    name: str
    remaining_pct: float
    resets_at: str | None


@dataclass(frozen=True)
class Usage:
    windows: tuple[Window, ...]
    limit_reached: bool


def min_remaining(usage: Usage) -> Window:
    return min(usage.windows, key=lambda window: window.remaining_pct)


class _NoRedirect(request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        # Keep the OAuth token on the usage endpoint.
        return None


def _fetch_json(url, *, headers, timeout):
    opener = request.build_opener(_NoRedirect())
    with opener.open(
        request.Request(url, headers=headers), timeout=timeout
    ) as response:
        return json.load(response)


def read(engine: str, *, runner=None, fetch=_fetch_json) -> Usage | None:
    """Read usage with an injectable Popen factory and JSON fetcher."""
    if runner is None:
        runner = subprocess.Popen
    try:
        if engine == "claude":
            return _read_claude(runner, fetch)
        if engine == "codex":
            return _read_codex(runner)
    except (
        OSError,
        subprocess.SubprocessError,
        HTTPException,
        AttributeError,
        KeyError,
        TypeError,
        ValueError,
        OverflowError,
    ):
        # Neither credentials nor provider error bodies belong in logs.
        return None
    return None


def logged_in(engine: str, *, run=subprocess.run) -> bool | None:
    """Ask the engine's own login command; None when it cannot tell."""
    command = (
        ["claude", "auth", "status"]
        if engine == "claude"
        else ["codex", "login", "status"]
    )
    try:
        done = run(
            command,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=_TIMEOUT,
            env=scrubbed_env(),
        )
    except (OSError, subprocess.SubprocessError):
        return None
    if engine == "claude":
        try:
            value = json.loads(done.stdout)["loggedIn"]
        except (ValueError, KeyError, TypeError):
            return None
        return value if isinstance(value, bool) else None
    if done.returncode == 0:
        return True
    return False if "not logged in" in (done.stdout + done.stderr).lower() else None


def _remaining(used):
    if type(used) not in (int, float) or not isfinite(used):
        raise ValueError("Invalid usage percentage")
    return max(0.0, min(100.0, 100.0 - used))


def _read_claude(runner, fetch):
    with runner(
        ["security", "find-generic-password", "-s", "Claude Code-credentials", "-w"],
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
    ) as process:
        try:
            credentials, _ = process.communicate(timeout=_TIMEOUT)
        except subprocess.TimeoutExpired:
            process.kill()
            raise
        if process.returncode != 0:
            return None
    token = json.loads(credentials)["claudeAiOauth"]["accessToken"]
    if not isinstance(token, str) or not token:
        return None
    data = fetch(
        "https://api.anthropic.com/api/oauth/usage",
        headers={
            "Authorization": f"Bearer {token}",
            "anthropic-beta": "oauth-2025-04-20",
            "User-Agent": "papercast-usage",
        },
        timeout=_TIMEOUT,
    )
    windows = []
    for key, name in (("five_hour", "5h"), ("seven_day", "7d")):
        if (window := data.get(key)) is not None:
            resets_at = window.get("resets_at")
            if resets_at is not None:
                datetime.fromisoformat(resets_at)
            windows.append(Window(name, _remaining(window["utilization"]), resets_at))
    return Usage(tuple(windows), False) if windows else None


def _read_codex(runner):
    deadline = monotonic() + _TIMEOUT
    with runner(
        ["codex", "app-server"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        env=scrubbed_env(),
    ) as process:
        try:
            data = _codex_rate_limits(process, deadline)
        finally:
            process.kill()
    return _parse_codex(data)


def _codex_rate_limits(process, deadline):
    def send(message):
        process.stdin.write(json.dumps(message).encode() + b"\n")
        process.stdin.flush()

    send(
        {
            "id": 1,
            "method": "initialize",
            "params": {"clientInfo": {"name": "papercast-usage", "version": "1.0.0"}},
        }
    )
    response_id = 1
    buffer = b""
    with selectors.DefaultSelector() as pipes:
        pipes.register(process.stdout, selectors.EVENT_READ)
        while True:
            remaining = deadline - monotonic()
            if remaining <= 0 or not pipes.select(remaining):
                raise TimeoutError
            chunk = os.read(process.stdout.fileno(), 65536)
            if not chunk:
                raise ValueError("App server closed before replying")
            buffer += chunk
            while b"\n" in buffer:
                line, _, buffer = buffer.partition(b"\n")
                message = json.loads(line)
                if message.get("id") != response_id:
                    continue
                if message.get("error") is not None:
                    raise ValueError("App server request failed")
                if response_id == 2:
                    return message["result"]["rateLimits"]
                send({"method": "initialized"})
                send({"id": 2, "method": "account/rateLimits/read"})
                response_id = 2


def _parse_codex(data):
    windows = []
    for key, default_name in (("primary", "5h"), ("secondary", "7d")):
        if (window := data.get(key)) is None:
            continue
        duration = window.get("windowDurationMins")
        # shortcut: report only 5h and 7d, expand when additional windows are supported
        name = (
            default_name if duration is None else {300: "5h", 10080: "7d"}.get(duration)
        )
        if name is None:
            continue
        timestamp = window.get("resetsAt")
        resets_at = (
            datetime.fromtimestamp(timestamp, UTC).isoformat().replace("+00:00", "Z")
            if timestamp is not None
            else None
        )
        windows.append(Window(name, _remaining(window["usedPercent"]), resets_at))
    limit_type = data.get("rateLimitReachedType")
    if limit_type is not None and not isinstance(limit_type, str):
        raise ValueError("Invalid rate limit type")
    return Usage(tuple(windows), bool(limit_type)) if windows or limit_type else None
