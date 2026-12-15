import json
import os
import subprocess
from urllib import request

import pytest

from papercast.engines import usage
from papercast.engines.usage import Usage, Window, min_remaining, read


def unexpected(*args, **kwargs):
    pytest.fail("Unexpected external call")


@pytest.fixture(autouse=True)
def block_external_calls(monkeypatch):
    monkeypatch.setattr(subprocess, "Popen", unexpected)
    monkeypatch.setattr(subprocess, "run", unexpected)
    monkeypatch.setattr(request, "build_opener", unexpected)
    monkeypatch.setattr(request, "urlopen", unexpected)


class Keychain:
    returncode = 0

    def __init__(self, credentials):
        self.credentials = credentials

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        pass

    def communicate(self, *, timeout):
        assert timeout == 20
        return self.credentials, None


def keychain_runner(credentials):
    def run(argv, **kwargs):
        assert argv == [
            "security",
            "find-generic-password",
            "-s",
            "Claude Code-credentials",
            "-w",
        ]
        assert kwargs == {
            "stdin": subprocess.DEVNULL,
            "stdout": subprocess.PIPE,
            "stderr": subprocess.DEVNULL,
        }
        return Keychain(credentials)

    return run


_CREDENTIALS = b'{"claudeAiOauth":{"accessToken":"fake-token"}}'


def test_claude_usage():
    def fetch(url, *, headers, timeout):
        assert url == "https://api.anthropic.com/api/oauth/usage"
        assert headers == {
            "Authorization": "Bearer fake-token",
            "anthropic-beta": "oauth-2025-04-20",
            "User-Agent": "papercast-usage",
        }
        assert timeout == 20
        return json.loads(
            """{
                "five_hour": {"utilization": 87.5, "resets_at": "2026-12-06T14:00:00Z"},
                "seven_day": {"utilization": -2, "resets_at": null},
                "seven_day_sonnet": {"utilization": 100, "resets_at": null}
            }"""
        )

    five_hour = Window("5h", 12.5, "2026-12-06T14:00:00Z")
    result = read("claude", runner=keychain_runner(_CREDENTIALS), fetch=fetch)
    assert result == Usage((five_hour, Window("7d", 100.0, None)), False)
    assert min_remaining(result) == five_hour


@pytest.mark.parametrize("credentials", [b"invalid json", b"{}", b"null"])
def test_claude_invalid_credentials(credentials):
    assert read("claude", runner=keychain_runner(credentials), fetch=unexpected) is None


@pytest.mark.parametrize(
    "payload",
    [
        {},
        {"five_hour": {"utilization": "80"}},
        {"five_hour": {"utilization": float("nan")}},
        {"five_hour": {"utilization": 50, "resets_at": "tomorrow"}},
    ],
)
def test_claude_invalid_usage(payload):
    assert (
        read(
            "claude",
            runner=keychain_runner(_CREDENTIALS),
            fetch=lambda *args, **kwargs: payload,
        )
        is None
    )


@pytest.mark.parametrize("stage", ["keychain", "http"])
def test_claude_errors_are_silent(stage, capsys):
    def fail(*args, **kwargs):
        raise OSError("fake-token")

    runner = fail if stage == "keychain" else keychain_runner(_CREDENTIALS)
    fetch = fail if stage == "http" else unexpected
    assert read("claude", runner=runner, fetch=fetch) is None
    assert capsys.readouterr() == ("", "")


class AppServer:
    def __init__(self, response):
        self.response = response
        self.messages = []
        self.killed = False

    def __call__(self, argv, **kwargs):
        assert argv == ["codex", "app-server"]
        assert kwargs["stderr"] == subprocess.DEVNULL
        return self

    def __enter__(self):
        reader, self.writer = os.pipe()
        self.stdout = os.fdopen(reader, "rb")
        self.stdin = self
        return self

    def __exit__(self, *exc):
        self.stdout.close()
        os.close(self.writer)

    def write(self, data):
        message = json.loads(data)
        self.messages.append(message)
        if message.get("id") == 1:
            os.write(
                self.writer,
                b'{"method":"account/updated"}\n{"id":1,"result":{"userAgent":"test"}}\n',
            )
        elif message.get("id") == 2:
            os.write(self.writer, self.response + b"\n")
        return len(data)

    def flush(self):
        pass

    def kill(self):
        self.killed = True


def test_codex_usage_and_handshake():
    server = AppServer(
        b"""{"id":2,"result":{"rateLimits":{
            "limitId":"codex","primary":{"usedPercent":112,"windowDurationMins":300,"resetsAt":3600},
            "secondary":{"usedPercent":40,"windowDurationMins":10080,"resetsAt":null},
            "rateLimitReachedType":"rate_limit_reached"
        }}}""".replace(b"\n", b"")
    )
    result = read("codex", runner=server, fetch=unexpected)
    assert result == Usage(
        (Window("5h", 0.0, "1970-01-01T01:00:00Z"), Window("7d", 60.0, None)),
        True,
    )
    assert server.messages == [
        {
            "id": 1,
            "method": "initialize",
            "params": {"clientInfo": {"name": "papercast-usage", "version": "1.0.0"}},
        },
        {"method": "initialized"},
        {"id": 2, "method": "account/rateLimits/read"},
    ]
    assert server.killed


def test_codex_weekly_primary_window():
    server = AppServer(
        b'{"id":2,"result":{"rateLimits":{"primary":{"usedPercent":86,'
        b'"windowDurationMins":10080},"secondary":null,"rateLimitReachedType":null}}}'
    )
    assert read("codex", runner=server) == Usage((Window("7d", 14, None),), False)


@pytest.mark.parametrize(
    "response",
    [b"invalid json", b'{"id":2,"error":{"message":"unavailable"}}', b'{"id":2}'],
)
def test_codex_invalid_response_kills_child(response):
    server = AppServer(response)
    assert read("codex", runner=server) is None
    assert server.killed


def test_codex_timeout_kills_child(monkeypatch):
    monkeypatch.setattr(usage, "_TIMEOUT", 0)
    server = AppServer(b"")
    assert read("codex", runner=server) is None
    assert server.killed


class Done:
    def __init__(self, returncode=0, stdout="", stderr=""):
        self.returncode, self.stdout, self.stderr = returncode, stdout, stderr


@pytest.mark.parametrize(
    ("engine", "done", "expected"),
    [
        ("claude", Done(0, '{"loggedIn": true}'), True),
        ("claude", Done(1, '{"loggedIn": false}'), False),
        ("claude", Done(0, "not json"), None),
        ("claude", Done(0, '{"loggedIn": "yes"}'), None),
        ("codex", Done(0, "Logged in using ChatGPT"), True),
        ("codex", Done(1, "Not logged in"), False),
        ("codex", Done(2, "", "crash"), None),
    ],
)
def test_logged_in_reads_the_engine_login_command(engine, done, expected):
    commands = []

    def run(command, **kwargs):
        commands.append(command)
        assert kwargs["timeout"] == 20
        return done

    assert usage.logged_in(engine, run=run) is expected
    assert commands == [
        ["claude", "auth", "status"]
        if engine == "claude"
        else ["codex", "login", "status"]
    ]


def test_logged_in_is_unknown_when_the_command_cannot_run():
    def run(command, **kwargs):
        raise subprocess.TimeoutExpired(command, 20)

    assert usage.logged_in("codex", run=run) is None
