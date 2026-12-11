import json
import os
import signal
from subprocess import CompletedProcess

import pytest
import test_connect
from test_connect import DEVICE_ID, DEVICE_SECRET, ID_TOKEN, PRIVATE

from papercast import cli, config, connect, lock, paths, sync

login = test_connect.login


def configure(home, login):
    path = paths.config_path(home)
    config.set_value(path, "sync.api_base_url", login.settings.sync.api_base_url)
    for key in config.GOOGLE_DESKTOP_KEYS:
        config.set_value(path, key, getattr(login.settings.sync, key.split(".")[1]))


def assert_private(home, output):
    log = paths.logs_dir(home) / "papercast.jsonl"
    if log.exists():
        output += log.read_text()
    assert all(secret not in output for secret in PRIVATE)


@pytest.mark.parametrize("invited", [True, False])
def test_phone_connect(home, login, monkeypatch, capsys, invited):
    configure(home, login)
    monkeypatch.setattr(cli.connect, "connect", login.connect)
    name = "휴대폰으로 듣기" * 15
    if not invited:
        login.backend_routes["/auth/google"] = (403, {"error": ID_TOKEN})
    with lock.acquire(paths.lock_path(home), {}):
        code = cli.main(["phone", "connect", "--name", name, "--json"])
    captured = capsys.readouterr()
    assert captured.err == ""
    assert_private(home, captured.out + captured.err)
    output = json.loads(captured.out)
    if invited:
        assert code == 0
        assert output == {
            "v": 1,
            "ok": True,
            "data": {"connected": True, "device_id": DEVICE_ID},
        }
        assert login.requests[2][1]["name"] == name[:80]
    else:
        assert code == 1
        assert output == {
            "v": 1,
            "ok": False,
            "error": {"code": "error", "message": "not_invited"},
        }


def test_phone_connect_missing_config(invoke):
    assert invoke("phone", "connect", exit_code=1)["error"] == {
        "code": "error",
        "message": "missing_api_base_url",
    }


@pytest.mark.parametrize("value", [None, "invalid", "-1", "0", str(os.getpid())])
def test_phone_cancel_without_target(home, invoke, monkeypatch, value):
    def unexpected(*_args, **_kwargs):
        pytest.fail("No process should be probed")

    pid_file = home / connect.PID_FILE
    if value is not None:
        home.mkdir()
        pid_file.write_text(value)
    monkeypatch.setattr(connect.os, "kill", unexpected)
    monkeypatch.setattr(connect.subprocess, "run", unexpected)
    assert invoke("phone", "cancel") == {"cancelled": False}
    assert pid_file.exists() == (value == str(os.getpid()))


@pytest.mark.parametrize("process", ["missing", "unrelated", "exits", "stuck"])
def test_phone_cancel(home, invoke, monkeypatch, process):
    pid = 12345 if os.getpid() != 12345 else 12346
    home.mkdir()
    pid_file = home / connect.PID_FILE
    pid_file.write_text(str(pid))
    signals = []
    elapsed = 0.0

    def run(argv, **kwargs):
        assert process != "missing"
        assert argv == ["ps", "-p", str(pid), "-o", "command="]
        assert kwargs == {
            "check": False,
            "capture_output": True,
            "text": True,
            "timeout": 5,
        }
        command = (
            "/usr/bin/echo papercast-cli phone connect"
            if process == "unrelated"
            else "/tool/bin/python3 /tool/bin/papercast-cli --json "
            "--home /Library/Application Support/Papercast phone connect"
        )
        return CompletedProcess(argv, 0, stdout=command)

    def kill(target, signum):
        assert target == pid
        signals.append(signum)
        if process == "missing" or process == "exits" and elapsed > 0:
            raise ProcessLookupError

    def sleep(delay):
        nonlocal elapsed
        assert 0 < delay <= 0.05
        elapsed += delay

    monkeypatch.setattr(connect.subprocess, "run", run)
    monkeypatch.setattr(connect.os, "kill", kill)
    monkeypatch.setattr(connect, "monotonic", lambda: elapsed)
    monkeypatch.setattr(connect, "sleep", sleep)
    if process == "stuck":
        assert (
            invoke("phone", "cancel", exit_code=1)["error"]["message"]
            == "cancel_failed"
        )
        assert pid_file.read_text() == str(pid)
        assert elapsed == 3
    else:
        assert invoke("phone", "cancel") == {"cancelled": process == "exits"}
        assert not pid_file.exists()
    assert [signum for signum in signals if signum] == (
        [signal.SIGTERM] if process in {"exits", "stuck"} else []
    )


@pytest.mark.parametrize("source", [None, "keychain", "env"])
def test_phone_status(home, login, monkeypatch, capsys, source):
    monkeypatch.delenv("PAPERCAST_DEVICE_ID", raising=False)
    monkeypatch.delenv("PAPERCAST_DEVICE_SECRET", raising=False)
    device_id = DEVICE_ID if source else None
    if source:
        configure(home, login)
    if source == "env":
        device_id = "env-" + DEVICE_ID
        monkeypatch.setenv("PAPERCAST_DEVICE_ID", device_id)
        monkeypatch.setenv("PAPERCAST_DEVICE_SECRET", DEVICE_SECRET)
    load_credentials = sync.load_credentials

    def read_keychain():
        assert source != "env"
        if source == "keychain":
            return json.dumps({"device_id": DEVICE_ID, "device_secret": DEVICE_SECRET})
        return ""

    monkeypatch.setattr(
        sync, "load_credentials", lambda: load_credentials(read_keychain=read_keychain)
    )
    assert cli.main(["phone", "status", "--json"]) == 0
    captured = capsys.readouterr()
    assert json.loads(captured.out)["data"] == {
        "api_base_url_set": source is not None,
        "client_id_set": source is not None,
        "client_secret_set": source is not None,
        "connected": source is not None,
        "source": source,
        "device_id": device_id,
    }
    assert captured.err == ""
    assert login.settings.sync.api_base_url not in captured.out
    assert_private(home, captured.out)


@pytest.mark.parametrize("returncode", [0, 44, 1])
def test_phone_disconnect(monkeypatch, invoke, returncode):
    calls = []

    def run(argv, **kwargs):
        calls.append((argv, kwargs))
        return CompletedProcess(argv, returncode, stderr=DEVICE_SECRET)

    delete_credentials = sync.delete_credentials
    monkeypatch.setattr(sync, "delete_credentials", lambda: delete_credentials(run=run))
    if returncode == 1:
        assert (
            invoke("phone", "disconnect", exit_code=1)["error"]["message"]
            == "keychain_delete_failed"
        )
    else:
        assert invoke("phone", "disconnect") == {
            "disconnected": True,
            "server_device_kept": True,
        }
    assert calls == [
        (
            [
                "security",
                "delete-generic-password",
                "-s",
                "papercast.device",
                "-a",
                "worker",
            ],
            {"text": True, "capture_output": True, "timeout": 10},
        )
    ]


@pytest.mark.parametrize("key", config.GOOGLE_DESKTOP_KEYS)
def test_google_config_round_trip_without_echo(home, invoke, key):
    value = "x" * 256
    for setting in (value, ""):
        assert invoke("config", "set", key, setting) == {
            "key": key,
            "value": None,
            "previous": None,
        }
        assert invoke("config", "get", key)["value"] == setting
        assert value not in repr(config.load(paths.config_path(home)))


@pytest.mark.parametrize("key", config.GOOGLE_DESKTOP_KEYS)
@pytest.mark.parametrize("value", ["private value", "x\x7f", "x\u0080", "x" * 257])
def test_google_config_rejects_invalid_values(home, invoke, key, value):
    error = invoke("config", "set", key, value, exit_code=1)["error"]
    assert error == {
        "code": "error",
        "message": f"Invalid value for config key {key!r}",
    }
    assert not paths.config_path(home).exists()

    home.mkdir()
    field = key.split(".")[1]
    paths.config_path(home).write_text(f"[sync]\n{field} = {json.dumps(value)}\n")
    with pytest.raises(ValueError, match="Invalid value for config key"):
        config.load(paths.config_path(home))
    assert (
        invoke("phone", "status", exit_code=1)["error"]["message"] == "invalid_config"
    )
