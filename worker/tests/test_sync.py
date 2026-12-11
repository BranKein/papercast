import base64
import json
import os
import re
import stat
import subprocess
import sys
from collections import defaultdict, deque
from datetime import UTC, datetime, timedelta
from hashlib import sha256
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Thread
from urllib.parse import quote, unquote, urlsplit

import pytest

from papercast import paths, runlog, sync

SECRET = "test-private-device-secret"
TOKEN = "test-worker-token"
SIGNATURE = "test-private-signature"
CREDENTIALS = sync.Credentials("test-device", SECRET)
CREATED = "2026-12-10T01:00:00Z"
NOW = datetime(2026, 12, 11, 2, 3, 4, tzinfo=UTC)
CONTENT_TYPES = {
    "script": "text/markdown",
    "timings": "application/json",
    "audio": "audio/mp4",
}
ARTIFACTS = [
    f"{step}:{kind}" for kind in CONTENT_TYPES for step in ("sign", "put", "complete")
]


class Backend(ThreadingHTTPServer):
    def __init__(self):
        super().__init__(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.server_port}"
        self.calls = []
        self.metadata = {}
        self.signed = {}
        self.uploaded = set()
        self.verified = defaultdict(list)
        self.failures = defaultdict(deque)
        self.handler_errors = []
        self.auth_count = 0

    @property
    def token(self):
        return f"{TOKEN}-{self.auth_count}"

    def handle_error(self, request, client_address):
        self.handler_errors.append(sys.exception())


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_args):
        pass

    def _reply(self, status, payload=None):
        body = b"" if payload is None else json.dumps(payload).encode()
        self.send_response(status)
        self.send_header("Content-Length", str(len(body)))
        if payload is not None:
            self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(body)

    def _call(self, action):
        server = self.server
        server.calls.append(action)
        if not server.failures[action]:
            return True
        status, code = server.failures[action].popleft()
        if code is not None:
            self._reply(
                status,
                {
                    "v": 1,
                    "ok": False,
                    "error": {
                        "code": code,
                        "message": f"{SECRET} {server.token} {server.url}/signed/x?sig={SIGNATURE}",
                    },
                },
            )
        elif status is not None:
            self._reply(status, {"message": "Gateway or object storage error"})
        return False

    def _json(self):
        assert self.headers["Content-Type"] == "application/json"
        return json.loads(self.rfile.read(int(self.headers["Content-Length"])))

    def _worker_id(self):
        parts = self.path.split("/")
        assert parts[:3] == ["", "worker", "episodes"]
        assert self.server.auth_count
        assert self.headers["Authorization"] == f"Bearer {self.server.token}"
        item_id = unquote(parts[3])
        assert quote(item_id, safe="") == parts[3]
        return item_id, parts[4:]

    def do_PUT(self):
        server = self.server
        if self.path.startswith("/signed/"):
            url = urlsplit(self.path)
            upload_id = url.path.rsplit("/", 1)[-1]
            assert url.query == f"sig={SIGNATURE}"
            assert self.headers.get("Authorization") is None
            _, kind, headers = server.signed[upload_id]
            assert all(self.headers[key] == value for key, value in headers.items())
            assert self.headers.get("Transfer-Encoding") is None
            body = self.rfile.read(int(self.headers["Content-Length"]))
            digest = base64.b64encode(sha256(body).digest()).decode()
            assert digest == self.headers["x-amz-checksum-sha256"]
            if self._call(f"put:{kind}"):
                server.uploaded.add(upload_id)
                self._reply(200)
            return

        item_id, suffix = self._worker_id()
        assert not suffix
        body = self._json()
        assert body.keys() == {
            "title",
            "authors",
            "year",
            "venue",
            "duration_s",
            "imported",
            "created_at",
        }
        assert isinstance(body["title"], str) and body["title"]
        assert isinstance(body["authors"], list) and all(
            isinstance(a, str) for a in body["authors"]
        )
        assert body["year"] is None or type(body["year"]) is int
        assert body["venue"] is None or isinstance(body["venue"], str)
        assert body["duration_s"] is None or (
            type(body["duration_s"]) in (int, float) and body["duration_s"] > 0
        )
        assert type(body["imported"]) is bool
        assert datetime.fromisoformat(body["created_at"]).tzinfo is not None
        if self._call("upsert"):
            server.metadata[item_id] = body
            self._reply(204)

    def do_POST(self):
        server = self.server
        if self.path == "/auth/device":
            assert self.headers.get("Authorization") is None
            assert self._json() == {
                "device_id": CREDENTIALS.device_id,
                "device_secret": SECRET,
            }
            if self._call("auth"):
                server.auth_count += 1
                self._reply(200, {"access": server.token})
            return

        item_id, suffix = self._worker_id()
        assert item_id in server.metadata
        body = self._json()
        if suffix == ["artifacts"]:
            assert body.keys() == {"kind", "sha256", "size", "content_type"}
            kind = body["kind"]
            assert body["content_type"] == CONTENT_TYPES[kind]
            assert re.fullmatch(r"[0-9a-f]{64}", body["sha256"])
            maximum = {"script": 2, "timings": 4, "audio": 256}[kind] * 1024 * 1024
            assert type(body["size"]) is int and 1 <= body["size"] <= maximum
            if self._call(f"sign:{kind}"):
                upload_id = f"upload-{len(server.signed)}"
                headers = {
                    "Content-Type": body["content_type"],
                    "Content-Length": str(body["size"]),
                    "x-amz-checksum-sha256": base64.b64encode(
                        bytes.fromhex(body["sha256"])
                    ).decode(),
                    "X-Signed-Test-Header": "required",
                }
                server.signed[upload_id] = (item_id, kind, headers)
                self._reply(
                    200,
                    {
                        "upload_id": upload_id,
                        "url": f"{server.url}/signed/{upload_id}?sig={SIGNATURE}",
                        "expires_at": "2026-12-11T02:13:04Z",
                        "headers": headers,
                    },
                )
        else:
            assert (
                len(suffix) == 3
                and suffix[0] == "artifacts"
                and suffix[2] == "complete"
            )
            kind = suffix[1]
            assert body.keys() == {"upload_id"}
            upload_id = body["upload_id"]
            assert upload_id in server.uploaded
            assert server.signed[upload_id][:2] == (item_id, kind)
            if self._call(f"complete:{kind}"):
                server.verified[item_id].append(kind)
                self._reply(204)


@pytest.fixture
def backend(monkeypatch):
    monkeypatch.setenv("no_proxy", "127.0.0.1")
    with Backend() as server:
        thread = Thread(target=server.serve_forever, kwargs={"poll_interval": 0.01})
        thread.start()
        try:
            yield server
        finally:
            server.shutdown()
            thread.join(timeout=5)
            assert not thread.is_alive()
            assert server.handler_errors == []


@pytest.fixture
def api(backend):
    return sync.Api(backend.url, CREDENTIALS, timeout=2)


@pytest.fixture
def log(home):
    runlog.configure(home, "test-sync")
    try:
        yield paths.logs_dir(home) / runlog.NAME
    finally:
        runlog.close()


def make_item(home, item_id="ep + 한글", *, extras=True):
    directory = paths.library_dir(home) / item_id
    directory.mkdir(parents=True)
    (directory / "episode.m4a").write_bytes(b"audio data")
    if extras:
        (directory / "script.md").write_text("# Script\n", encoding="utf-8")
        (directory / "timings.json").write_text(
            '{"duration_s": 2.75}', encoding="utf-8"
        )
        (directory / "script.json").write_text('{"draft": true}', encoding="utf-8")
    return directory, {
        "id": item_id,
        "title": "그래프 논문",
        "authors": ["Alice", "Bob"],
        "year": 2026,
        "venue": "Archive",
        "stages": {"audio": {"state": "done", "imported": not extras}},
        "created_at": CREATED,
    }


def execute(home, api, *items):
    return sync.run(home, items, api=api, now=lambda: NOW)


def test_upload_and_skip_unchanged_episode(home, api, backend, log, monkeypatch):
    directory, item = make_item(home)
    episode_id = item["id"]
    assert execute(home, api, item) == sync.SyncResult(uploaded=[episode_id])
    assert backend.calls == ["auth", "upsert", *ARTIFACTS]
    assert backend.verified[episode_id] == ["script", "timings", "audio"]
    assert backend.metadata[episode_id] == {
        "title": "그래프 논문",
        "authors": ["Alice", "Bob"],
        "year": 2026,
        "venue": "Archive",
        "duration_s": 2.75,
        "imported": False,
        "created_at": CREATED,
    }
    state = sync.read_state(directory)
    assert state["state"] == "uploaded"
    assert (
        state["error"] is None and state["failed_at"] is None and state["attempts"] == 0
    )
    assert state["uploaded_at"] == "2026-12-11T02:03:04Z"
    assert state["artifacts"].keys() == {"script", "timings", "audio"}
    assert stat.S_IMODE((directory / "sync.json").stat().st_mode) == 0o600
    entries = [json.loads(line) for line in log.read_text().splitlines()]
    assert [(event["event"], event["item"], event["kinds"]) for event in entries] == [
        ("sync_uploaded", episode_id, ["script", "timings", "audio"]),
    ]

    def unexpected_hash(*_args):
        pytest.fail("Unchanged files must not be hashed")

    monkeypatch.setattr(sync, "file_digest", unexpected_hash)
    backend.calls.clear()
    unused_api = sync.Api(backend.url, CREDENTIALS)
    assert execute(home, unused_api, item) == sync.SyncResult(skipped=[episode_id])
    assert backend.calls == []
    assert sync.read_state(directory) == state


def test_touch_and_then_change_script(home, api, backend):
    directory, item = make_item(home)
    execute(home, api, item)
    backend.calls.clear()
    script = directory / "script.md"
    original = sync.read_state(directory)["artifacts"]["script"]
    touched = original["mtime_ns"] + 1_000_000_000
    os.utime(script, ns=(touched, touched))
    assert execute(home, api, item).skipped == [item["id"]]
    assert backend.calls == []
    assert sync.read_state(directory)["artifacts"]["script"] == {
        **original,
        "mtime_ns": touched,
    }

    script.write_text("# Revised script", encoding="utf-8")
    assert execute(home, api, item).uploaded == [item["id"]]
    assert backend.calls == ["upsert", *ARTIFACTS[:3]]


def test_metadata_only_update(home, api, backend):
    _, item = make_item(home)
    execute(home, api, item)
    backend.calls.clear()
    item["venue"] = "Journal"
    assert execute(home, api, item).uploaded == [item["id"]]
    assert backend.calls == ["upsert"]
    assert backend.metadata[item["id"]]["venue"] == "Journal"


def test_resume_after_complete_failure_and_keep_secrets_out_of_state_and_log(
    home, api, backend, log
):
    directory, item = make_item(home)
    next_dir, next_item = make_item(home, "next")
    backend.failures["complete:audio"].extend([(500, "temporary_failure")] * 2)
    for attempts in (1, 2):
        result = execute(home, api, item, next_item)
        assert result == sync.SyncResult(
            failed=[{"id": item["id"], "error": "temporary_failure"}],
            stopped="temporary_failure",
        )
        assert sync.read_state(next_dir) is None
        state = sync.read_state(directory)
        assert state["state"] == "failed" and state["attempts"] == attempts
        assert (
            state["error"] == "temporary_failure"
            and state["failed_at"] == "2026-12-11T02:03:04Z"
        )
        assert state["artifacts"].keys() == {"script", "timings"}
        for content in (log.read_text(), (directory / "sync.json").read_text()):
            assert not any(
                value in content for value in (SECRET, TOKEN, SIGNATURE, backend.url)
            )

    entries = [json.loads(line) for line in log.read_text().splitlines()]
    assert [
        (e["event"], e["item"], e["kind"], e["code"], e["status"]) for e in entries
    ] == [
        ("sync_failed", item["id"], "audio", "temporary_failure", 500),
    ] * 2
    backend.calls.clear()
    assert execute(home, api, item).uploaded == [item["id"]]
    assert backend.calls == ["upsert", *ARTIFACTS[-3:]]
    state = sync.read_state(directory)
    assert state["state"] == "uploaded" and state["attempts"] == 0
    assert state["error"] is None and state["failed_at"] is None


def test_closed_port_stops_once_and_preserves_existing_state(home, api, backend, log):
    directory, item = make_item(home)
    fresh_dir, fresh = make_item(home, "fresh")
    later_dir, later = make_item(home, "later")
    execute(home, api, item)
    old = (directory / "sync.json").read_bytes()
    (directory / "script.md").write_text("# New script", encoding="utf-8")
    backend.shutdown()
    backend.server_close()

    assert execute(home, api, item, later) == sync.SyncResult(offline=True)
    assert (directory / "sync.json").read_bytes() == old
    assert sync.read_state(later_dir) is None
    assert execute(home, api, fresh, later) == sync.SyncResult(offline=True)
    assert sync.read_state(fresh_dir)["state"] == "pending"
    assert sync.read_state(later_dir) is None
    entries = [json.loads(line) for line in log.read_text().splitlines()]
    assert [event["item"] for event in entries if event["event"] == "sync_offline"] == [
        item["id"],
        fresh["id"],
    ]


def test_offline_after_first_artifact_keeps_checkpoint(home, api, backend):
    directory, item = make_item(home)
    backend.failures["sign:timings"].append((None, None))
    assert execute(home, api, item) == sync.SyncResult(offline=True)
    state = sync.read_state(directory)
    assert state["state"] == "pending"
    assert state["artifacts"].keys() == {"script"}
    backend.calls.clear()
    assert execute(home, api, item).uploaded == [item["id"]]
    assert backend.calls == ["upsert", *ARTIFACTS[3:]]


@pytest.mark.parametrize("status", [401, 403, 429])
def test_auth_failure_or_rate_limit_stops_before_next_item(home, api, backend, status):
    _, item = make_item(home)
    next_dir, next_item = make_item(home, "next")
    backend.failures["auth"].append((status, None))
    assert execute(home, api, item, next_item) == sync.SyncResult(
        stopped=f"http_{status}",
        failed=[{"id": item["id"], "error": f"http_{status}"}],
    )
    assert backend.calls == ["auth"]
    assert sync.read_state(next_dir) is None


@pytest.mark.parametrize("failures", [1, 2])
def test_worker_401_reauthenticates_once(home, api, backend, failures):
    directory, item = make_item(home, extras=False)
    backend.failures["upsert"].extend([(401, None)] * failures)
    result = execute(home, api, item)
    if failures == 1:
        assert result == sync.SyncResult(uploaded=[item["id"]])
        assert backend.calls == ["auth", "upsert", "auth", "upsert", *ARTIFACTS[-3:]]
    else:
        assert result == sync.SyncResult(
            stopped="http_401", failed=[{"id": item["id"], "error": "http_401"}]
        )
        assert backend.calls == ["auth", "upsert", "auth", "upsert"]
        assert sync.read_state(directory)["state"] == "failed"


def test_storage_403_is_item_failure_and_error_code_cannot_echo_token(
    home, api, backend, log
):
    directory, item = make_item(home, extras=False)
    _, next_item = make_item(home, "next", extras=False)
    backend.failures["put:audio"].append((403, f"{TOKEN}-1"))
    assert execute(home, api, item, next_item) == sync.SyncResult(
        uploaded=[next_item["id"]],
        failed=[{"id": item["id"], "error": "http_403"}],
    )
    assert backend.auth_count == 1
    for content in (log.read_text(), (directory / "sync.json").read_text()):
        assert not any(
            value in content for value in (SECRET, TOKEN, SIGNATURE, backend.url)
        )


def test_imported_audio_only_and_missing_metadata(home, api, backend):
    _, item = make_item(home, extras=False)
    for key in ("title", "authors", "year", "venue", "created_at"):
        del item[key]
    assert execute(home, api, item).uploaded == [item["id"]]
    assert backend.calls == ["auth", "upsert", *ARTIFACTS[-3:]]
    assert backend.metadata[item["id"]] == {
        "title": item["id"],
        "authors": [],
        "year": None,
        "venue": None,
        "duration_s": None,
        "imported": True,
        "created_at": "2026-12-11T02:03:04Z",
    }
    backend.calls.clear()
    result = sync.run(home, [item], api=api, now=lambda: NOW + timedelta(days=1))
    assert result.skipped == [item["id"]]
    assert backend.calls == []


@pytest.mark.parametrize(
    ("name", "maximum"), [("script.md", 2), ("timings.json", 4), ("episode.m4a", 256)]
)
def test_size_limit_fails_without_network(home, api, backend, name, maximum):
    directory, item = make_item(home)
    with (directory / name).open("r+b") as stream:
        stream.truncate(maximum * 1024 * 1024 + 1)
    assert execute(home, api, item) == sync.SyncResult(
        failed=[{"id": item["id"], "error": "too_large"}]
    )
    assert backend.calls == []
    state = sync.read_state(directory)
    assert state["state"] == "failed" and state["error"] == "too_large"


def test_skip_items_without_completed_local_audio(home, api, backend):
    first_dir, first = make_item(home)
    second_dir, second = make_item(home, "next")
    first["stages"]["audio"]["state"] = "pending"
    (second_dir / "episode.m4a").unlink()
    assert execute(home, api, first, second) == sync.SyncResult(
        skipped=[first["id"], second["id"]]
    )
    assert backend.calls == []
    assert sync.read_state(first_dir) is sync.read_state(second_dir) is None


def test_run_can_load_item_by_id(home, api, backend, rendered_episode):
    directory = rendered_episode()
    assert execute(home, api, directory.name).uploaded == [directory.name]
    assert backend.verified[directory.name] == ["timings", "audio"]


@pytest.mark.parametrize(
    ("returncode", "stdout", "expected"),
    [
        (
            0,
            json.dumps({"device_id": CREDENTIALS.device_id, "device_secret": SECRET}),
            CREDENTIALS,
        ),
        (44, "", None),
        (0, "not json", None),
        (0, '{"device_id":"missing-secret"}', None),
    ],
)
def test_keychain_credentials(monkeypatch, returncode, stdout, expected):
    def keychain(argv, **kwargs):
        assert argv == [
            "security",
            "find-generic-password",
            "-s",
            "papercast.device",
            "-a",
            "worker",
            "-w",
        ]
        assert kwargs == {
            "capture_output": True,
            "text": True,
            "timeout": 10,
            "check": False,
        }
        return subprocess.CompletedProcess(argv, returncode, stdout, "")

    monkeypatch.setattr(sync.subprocess, "run", keychain)
    assert sync.load_credentials(env={"PAPERCAST_DEVICE_ID": "incomplete"}) == expected


def test_environment_credentials_take_precedence(monkeypatch):
    def missing_security(*_args, **_kwargs):
        raise FileNotFoundError

    monkeypatch.setattr(sync.subprocess, "run", missing_security)
    assert sync.load_credentials(env={}) is None

    def unexpected_keychain(*_args, **_kwargs):
        pytest.fail("Environment credentials take priority")

    monkeypatch.setattr(sync.subprocess, "run", unexpected_keychain)
    env = {
        "PAPERCAST_DEVICE_ID": CREDENTIALS.device_id,
        "PAPERCAST_DEVICE_SECRET": SECRET,
    }
    assert sync.load_credentials(env=env) == CREDENTIALS
    assert SECRET not in repr(CREDENTIALS)
