import json
from contextlib import closing

import pytest
import test_cli_tick
import test_sync
from test_cli_tick import add_paper, runs
from test_sync import CREDENTIALS, SECRET, Backend

from papercast import cli, db, lock, paths, queue, sync
from papercast.stages import audio

fake = test_cli_tick.fake
backend = test_sync.backend


@pytest.fixture(autouse=True)
def credentials(monkeypatch):
    monkeypatch.setenv("PAPERCAST_DEVICE_ID", CREDENTIALS.device_id)
    monkeypatch.setenv("PAPERCAST_DEVICE_SECRET", SECRET)


def configure_sync(home, url):
    home.mkdir(parents=True, exist_ok=True)
    with paths.config_path(home).open("a", encoding="utf-8") as stream:
        stream.write(f'\n[sync]\napi_base_url = "{url}"\n')


def assert_private(home, output):
    assert SECRET not in output
    for path in [
        paths.logs_dir(home) / "papercast.jsonl",
        *home.glob("library/*/sync.json"),
    ]:
        if path.exists():
            assert SECRET not in path.read_text()


@pytest.mark.parametrize("missing", ["config", "credentials"])
def test_sync_requires_configuration(home, monkeypatch, capsys, missing):
    url = "https://private-backend.example"
    if missing == "credentials":
        configure_sync(home, url)
        monkeypatch.setattr(sync, "load_credentials", lambda: None)
    assert cli.main(["sync", "--json"]) == 1
    output = capsys.readouterr().out
    payload = json.loads(output)
    assert payload["error"] == {
        "code": "error",
        "message": "Set sync.api_base_url and connect this Mac to your account first",
    }
    assert url not in output
    assert_private(home, output)


def test_sync_upload_skip_and_id_selection(
    home, backend, rendered_episode, invoke, capsys
):
    first = rendered_episode()
    second = rendered_episode("2611.00002")
    configure_sync(home, backend.url)
    assert cli.main(["sync", first.name, "--json"]) == 0
    output = capsys.readouterr().out
    assert json.loads(output)["data"] == {
        "uploaded": [first.name],
        "skipped": [],
        "failed": [],
        "offline": False,
        "stopped": None,
    }
    assert second.name not in backend.metadata
    assert invoke("sync")["skipped"] == [first.name]
    assert set(backend.metadata) == {first.name, second.name}
    state = invoke("show", first.name)["item"]["sync"]
    assert state["state"] == "uploaded"
    assert set(state) == {"state", "error", "uploaded_at"}
    assert_private(home, output)


def test_sync_not_found_and_busy(home, backend, invoke):
    configure_sync(home, backend.url)
    assert invoke("sync", "missing", exit_code=3)["error"]["code"] == "not_found"
    with lock.acquire(paths.lock_path(home), {}):
        assert invoke("sync", exit_code=4)["error"]["code"] == "busy"


@pytest.mark.parametrize(
    "status,code,exit_code", [(400, "invalid", 6), (503, "unavailable", 1)]
)
def test_sync_failure_exit_codes(
    home, backend, rendered_episode, invoke, status, code, exit_code
):
    item = rendered_episode().name
    configure_sync(home, backend.url)
    backend.failures["upsert"].append((status, code))
    payload = invoke("sync", exit_code=exit_code)
    assert payload["data"]["failed"] == [{"id": item, "error": code}]
    assert payload["data"]["stopped"] == (code if exit_code == 1 else None)
    if exit_code == 1:
        assert payload["error"]["message"] == f"Upload stopped: {code}"
    assert_private(home, json.dumps(payload))


@pytest.fixture
def fake_audio(fake, home, monkeypatch):
    with paths.config_path(home).open("a") as stream:
        stream.write('\n[audio]\nbackend = "fake"\n')
    render = audio.render

    def render_fake(*args, **kwargs):
        return render(
            *args, **kwargs, convert=lambda wav, m4a: m4a.write_bytes(b"fake audio")
        )

    monkeypatch.setattr(audio, "render", render_fake)


@pytest.mark.parametrize("mode", ["tick", "run"])
@pytest.mark.parametrize(
    "connection",
    [
        "online",
        "offline",
        "unconfigured",
        "no_credentials",
        "server_error",
        "exception",
    ],
)
def test_automatic_sync(
    home, fake_audio, backend, monkeypatch, capsys, mode, connection
):
    item = add_paper(home, target="audio")
    if connection == "offline":
        with Backend() as stopped:
            url = stopped.url
    else:
        url = backend.url
    if connection != "unconfigured":
        configure_sync(home, url)
    if connection == "no_credentials":
        monkeypatch.setattr(sync, "load_credentials", lambda: None)
    if connection == "server_error":
        backend.failures["upsert"].append((503, "unavailable"))
    if connection == "exception":

        def broken(*args, **kwargs):
            raise RuntimeError("unexpected upload failure")

        monkeypatch.setattr(sync, "run", broken)
    args = [] if mode == "tick" else ["--item", item]
    assert cli.main([mode, *args, "--json"]) == 0
    output = capsys.readouterr().out
    data = json.loads(output)["data"]
    assert data["summary"] == {
        "items_started": 1,
        "stages_done": 3,
        "stages_failed": 0,
        "stopped": None,
    }
    assert data["exit_code"] == 0
    assert runs(home)[0]["exit_code"] == 0
    assert cli.main(["show", item, "--json"]) == 0
    output += (shown := capsys.readouterr().out)
    state = json.loads(shown)["data"]["item"]["sync"]
    if connection == "online":
        assert data["sync"]["uploaded"] == [item]
        assert state["state"] == "uploaded"
        assert backend.verified[item] == ["script", "timings", "audio"]
    elif connection == "offline":
        assert data["sync"]["offline"] is True
        assert state["state"] == "pending"
    elif connection == "server_error":
        assert data["sync"]["stopped"] == "unavailable"
        assert state["state"] == "failed"
    else:
        assert "sync" not in data
        assert state is None
        log = (paths.logs_dir(home) / "papercast.jsonl").read_text()
        assert {
            "unconfigured": "not_configured",
            "no_credentials": "no_credentials",
            "exception": '"code": "sync"',
        }[connection] in log
    assert_private(home, output)


@pytest.mark.parametrize(
    "contents", ["{", "[]", '{"v":2}', '{"v":1,"state":"uploaded"}']
)
def test_show_invalid_sync_state(home, rendered_episode, invoke, contents):
    directory = rendered_episode()
    (directory / "sync.json").write_text(contents)
    assert invoke("show", directory.name)["item"]["sync"] is None


def test_tick_uploads_previous_ready_items(
    home, fake, backend, rendered_episode, invoke
):
    item = rendered_episode().name
    configure_sync(home, backend.url)
    data = invoke("tick")
    assert data["items"] == []
    assert data["sync"]["uploaded"] == [item]
    with closing(db.connect(paths.db_path(home))) as connection:
        assert (
            queue.item_json(home, queue.get_row(connection, item))["sync"]["state"]
            == "uploaded"
        )
