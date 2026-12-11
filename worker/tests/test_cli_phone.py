import json
from subprocess import CompletedProcess

import pytest
import test_connect
from test_connect import DEVICE_ID, DEVICE_SECRET, ID_TOKEN, PRIVATE

from papercast import cli, config, lock, paths, sync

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
