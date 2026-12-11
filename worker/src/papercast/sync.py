"""Publish completed local episodes and remember verified uploads."""

import json
import os
import re
import subprocess
from collections.abc import Iterable
from contextlib import ExitStack, closing
from dataclasses import dataclass, field
from datetime import UTC, datetime
from hashlib import file_digest, sha256
from http.client import HTTPException
from math import isfinite
from pathlib import Path
from tempfile import NamedTemporaryFile
from urllib.error import HTTPError, URLError
from urllib.parse import quote, urlsplit
from urllib.request import HTTPRedirectHandler, Request, build_opener

from papercast import db, queue, runlog
from papercast.config import parse_sync_api_base_url
from papercast.paths import db_path

# Keep these limits and content types in step with backend worker_upload.ARTIFACTS.
_ARTIFACTS = {
    "script": ("script.md", "text/markdown", 2 * 1024 * 1024),
    "timings": ("timings.json", "application/json", 4 * 1024 * 1024),
    "audio": ("episode.m4a", "audio/mp4", 256 * 1024 * 1024),
}


@dataclass(frozen=True)
class Credentials:
    device_id: str
    device_secret: str = field(repr=False)


def _read_keychain() -> str:
    result = subprocess.run(
        [
            "security",
            "find-generic-password",
            "-s",
            "papercast.device",
            "-a",
            "worker",
            "-w",
        ],
        capture_output=True,
        text=True,
        timeout=10,
        check=False,
    )
    return result.stdout if result.returncode == 0 else ""


def load_credentials(
    env=os.environ, read_keychain=_read_keychain
) -> Credentials | None:
    device_id, secret = (
        env.get("PAPERCAST_DEVICE_ID"),
        env.get("PAPERCAST_DEVICE_SECRET"),
    )
    if device_id and secret:
        return Credentials(device_id, secret)
    try:
        data = json.loads(read_keychain())
    except (OSError, subprocess.SubprocessError, ValueError, TypeError):
        return None
    if isinstance(data, dict):
        device_id, secret = data.get("device_id"), data.get("device_secret")
        if (
            isinstance(device_id, str)
            and device_id
            and isinstance(secret, str)
            and secret
        ):
            return Credentials(device_id, secret)
    return None


def save_credentials(credentials: Credentials, run=subprocess.run) -> None:
    payload = json.dumps(
        {"device_id": credentials.device_id, "device_secret": credentials.device_secret}
    ).encode("utf-8")
    command = (
        f"add-generic-password -U -s papercast.device -a worker -X {payload.hex()}\n"
    )
    # security's interactive input buffer is 4096 bytes.
    if len(command) >= 4096:
        raise OSError("keychain_write_failed")
    try:
        result = run(
            ["security", "-i"],
            input=command,
            text=True,
            capture_output=True,
            timeout=10,
        )
    except (OSError, subprocess.SubprocessError, UnicodeError):
        raise OSError("keychain_write_failed") from None
    if result.returncode != 0:
        raise OSError("keychain_write_failed")


def delete_credentials(run=subprocess.run) -> None:
    try:
        result = run(
            [
                "security",
                "delete-generic-password",
                "-s",
                "papercast.device",
                "-a",
                "worker",
            ],
            text=True,
            capture_output=True,
            timeout=10,
        )
    except (OSError, subprocess.SubprocessError, UnicodeError):
        raise OSError("keychain_delete_failed") from None
    # errSecItemNotFound (-25300) truncated to an unsigned process exit status.
    if result.returncode not in (0, 44):
        raise OSError("keychain_delete_failed")


class Offline(Exception):
    def __init__(self):
        super().__init__("offline")


class ApiError(Exception):
    def __init__(self, status: int | None, code: str):
        super().__init__(code)
        self.status = status
        self.code = code
        self.stop = status == 429 or (status is not None and 500 <= status <= 599)
        self.kind = "metadata"


class _NoRedirects(HTTPRedirectHandler):
    # A redirect could forward worker credentials or change a signed PUT.
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


class Api:
    def __init__(self, base_url: str, credentials: Credentials, timeout: float = 30):
        self._base_url = parse_sync_api_base_url(base_url)
        self._credentials = credentials
        self._timeout = timeout
        self._access = None
        self._opener = build_opener(_NoRedirects())

    def _error_code(self, response: HTTPError) -> str:
        try:
            with response:
                payload = json.loads(response.read(65536))
            if payload["v"] == 1 and payload["ok"] is False:
                code = payload["error"]["code"]
                if (
                    isinstance(code, str)
                    and re.fullmatch(r"[A-Za-z0-9_-]{1,64}", code)
                    and not any(
                        secret and secret in code
                        for secret in (self._credentials.device_secret, self._access)
                    )
                ):
                    return code
        except (ValueError, TypeError, KeyError, OSError, HTTPException):
            pass
        return f"http_{response.code}"

    def _request(self, method, url, body, headers, *, expected=None):
        try:
            request = Request(url, body, headers, method=method)
            with self._opener.open(request, timeout=self._timeout) as response:
                if expected is None:
                    return
                if response.status != expected:
                    raise ApiError(502, "invalid_response")
                if expected == 200:
                    payload = json.load(response)
                    if not isinstance(payload, dict):
                        raise ApiError(502, "invalid_response")
                    return payload
                return
        except HTTPError as error:
            failure = ApiError(error.code, self._error_code(error))
        except (URLError, OSError, HTTPException):
            failure = Offline()
        except ValueError:
            failure = ApiError(502, "invalid_response")
        # Exceptions from urllib can include request URLs and headers.
        raise failure

    def access(self) -> str:
        if self._access is None:
            body = {
                "device_id": self._credentials.device_id,
                "device_secret": self._credentials.device_secret,
            }
            try:
                payload = self._request(
                    "POST",
                    self._base_url + "/auth/device",
                    json.dumps(body).encode(),
                    {"Content-Type": "application/json"},
                    expected=200,
                )
            except ApiError as error:
                if error.status in (401, 403):
                    error.stop = True
                raise
            token = payload.get("access")
            if not isinstance(token, str) or not re.fullmatch(r"[!-~]+", token):
                raise ApiError(502, "invalid_response")
            self._access = token
        return self._access

    def _worker(self, method, path, payload, *, expected):
        url = self._base_url + path
        body = json.dumps(payload).encode()
        for attempt in range(2):
            headers = {
                "Content-Type": "application/json",
                "Authorization": f"Bearer {self.access()}",
            }
            try:
                return self._request(method, url, body, headers, expected=expected)
            except ApiError as error:
                if error.status != 401:
                    raise
                self._access = None
                if attempt == 1:
                    error.stop = True
                    raise

    def upsert_episode(self, episode_id: str, metadata: dict) -> None:
        self._worker(
            "PUT",
            f"/worker/episodes/{quote(episode_id, safe='')}",
            metadata,
            expected=204,
        )

    def sign(
        self, episode_id: str, kind: str, sha256: str, size: int, content_type: str
    ) -> dict:
        path = f"/worker/episodes/{quote(episode_id, safe='')}/artifacts"
        body = {
            "kind": kind,
            "sha256": sha256,
            "size": size,
            "content_type": content_type,
        }
        signed = self._worker("POST", path, body, expected=200)
        headers = signed.get("headers")
        if (
            not isinstance(signed.get("upload_id"), str)
            or not isinstance(signed.get("url"), str)
            or not isinstance(headers, dict)
            or not {"Content-Type", "Content-Length", "x-amz-checksum-sha256"}
            <= headers.keys()
            or not all(isinstance(value, str) for value in headers.values())
        ):
            raise ApiError(502, "invalid_response")
        return signed

    def put(self, url: str, headers: dict, path: Path) -> None:
        try:
            parsed = urlsplit(url)
            parse_sync_api_base_url(f"{parsed.scheme}://{parsed.netloc}")
        except ValueError:
            parsed = None
        if parsed is None:
            raise ApiError(502, "invalid_response")
        headers = {
            name: value
            for name, value in headers.items()
            if name.lower() != "authorization"
        }
        try:
            with path.open("rb") as stream:
                self._request("PUT", url, stream, headers)
                return
        except OSError:
            pass
        raise Offline()

    def complete(self, episode_id: str, kind: str, upload_id: str) -> None:
        path = (
            f"/worker/episodes/{quote(episode_id, safe='')}/artifacts/{kind}/complete"
        )
        self._worker("POST", path, {"upload_id": upload_id}, expected=204)


def _now() -> datetime:
    return datetime.now(UTC)


def _utc_text(value: datetime) -> str:
    return value.astimezone(UTC).isoformat().replace("+00:00", "Z")


def read_state(item_dir: Path) -> dict | None:
    try:
        state = json.loads((item_dir / "sync.json").read_text(encoding="utf-8"))
    except (FileNotFoundError, ValueError):
        return None
    if (
        isinstance(state, dict)
        and state.get("v") == 1
        and isinstance(state.get("artifacts"), dict)
        and isinstance(state.get("attempts"), int)
    ):
        return state
    return None


def write_state(item_dir: Path, state: dict) -> None:
    temporary = None
    try:
        with NamedTemporaryFile(
            mode="w", encoding="utf-8", dir=item_dir, delete=False
        ) as stream:
            temporary = Path(stream.name)
            os.fchmod(stream.fileno(), 0o600)
            json.dump(state, stream, sort_keys=True)
            stream.write("\n")
        os.replace(temporary, item_dir / "sync.json")
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)


def _pending_state() -> dict:
    return {
        "v": 1,
        "state": "pending",
        "metadata_sha256": None,
        "artifacts": {},
        "uploaded_at": None,
        "error": None,
        "attempts": 0,
        "failed_at": None,
    }


def _duration(item_dir: Path) -> float | None:
    path = item_dir / "timings.json"
    if not path.is_file():
        return None
    try:
        with path.open(encoding="utf-8") as stream:
            timings = json.load(stream)
        value = timings.get("duration_s") if isinstance(timings, dict) else None
        if type(value) in (int, float) and value > 0 and isfinite(value):
            return value
    except (FileNotFoundError, ValueError, OverflowError):
        pass
    return None


def _metadata(item_dir: Path, item: dict, state: dict, audio: dict, now) -> dict:
    created_at = item.get("created_at")
    if not created_at:
        # Reuse a synthesized timestamp so metadata stays stable across retries.
        created_at = state.get("created_at") or _utc_text(now())
        state["created_at"] = created_at
    return {
        "title": item.get("title") or item["id"],
        "authors": item.get("authors") or [],
        "year": item.get("year"),
        "venue": item.get("venue"),
        "duration_s": _duration(item_dir),
        "imported": audio.get("imported") is True,
        "created_at": created_at,
    }


def _changes(item_dir: Path, artifacts: dict):
    unchanged = {}
    uploads = {}
    for kind, (name, _, maximum) in _ARTIFACTS.items():
        path = item_dir / name
        if not path.is_file():
            continue
        stat = path.stat()
        if stat.st_size > maximum:
            error = ApiError(None, "too_large")
            error.kind = kind
            raise error
        previous = artifacts.get(kind, {})
        if stat.st_size == previous.get("size") and stat.st_mtime_ns == previous.get(
            "mtime_ns"
        ):
            continue
        with path.open("rb") as stream:
            digest = file_digest(stream, "sha256").hexdigest()
        current = {"sha256": digest, "size": stat.st_size, "mtime_ns": stat.st_mtime_ns}
        if digest == previous.get("sha256"):
            unchanged[kind] = current
        else:
            uploads[kind] = current
    return unchanged, uploads


def _upload(
    api: Api, episode_id: str, item_dir: Path, kind: str, artifact: dict
) -> None:
    name, content_type, _ = _ARTIFACTS[kind]
    try:
        signed = api.sign(
            episode_id, kind, artifact["sha256"], artifact["size"], content_type
        )
        api.put(signed["url"], signed["headers"], item_dir / name)
        api.complete(episode_id, kind, signed["upload_id"])
    except ApiError as error:
        error.kind = kind
        raise


def sync_item(api: Api, home: Path, item: dict, *, now=_now) -> str:
    episode_id = item["id"]
    audio = item.get("stages", {}).get("audio", {})
    if audio.get("state") != "done":
        return "skipped"
    item_dir = queue._writable_item_dir(home, episode_id)
    if not (item_dir / "episode.m4a").is_file():
        return "skipped"

    previous = read_state(item_dir)
    state = _pending_state() | (previous or {})
    state["artifacts"] = state["artifacts"].copy()
    try:
        unchanged, uploads = _changes(item_dir, state["artifacts"])
        metadata = _metadata(item_dir, item, state, audio, now)
        digest = sha256(json.dumps(metadata, sort_keys=True).encode()).hexdigest()
        upsert = bool(uploads) or digest != state["metadata_sha256"]
        if upsert:
            api.upsert_episode(episode_id, metadata)
            state["metadata_sha256"] = digest
        for kind, artifact in uploads.items():
            _upload(api, episode_id, item_dir, kind, artifact)
            state["artifacts"][kind] = artifact
            write_state(item_dir, state)
    except Offline:
        if previous is None and read_state(item_dir) is None:
            write_state(item_dir, _pending_state())
        raise
    except ApiError as error:
        state.update(
            state="failed",
            error=error.code,
            attempts=state["attempts"] + 1,
            failed_at=_utc_text(now()),
        )
        write_state(item_dir, state)
        runlog.write(
            "sync_failed",
            item=episode_id,
            kind=error.kind,
            code=error.code,
            status=error.status,
        )
        raise

    if upsert or state["state"] != "uploaded":
        state.update(
            state="uploaded",
            error=None,
            attempts=0,
            uploaded_at=_utc_text(now()),
            failed_at=None,
        )
    state["artifacts"].update(unchanged)
    if state != previous:
        write_state(item_dir, state)
    if upsert:
        runlog.write("sync_uploaded", item=episode_id, kinds=list(uploads))
        return "uploaded"
    return "skipped"


@dataclass
class SyncResult:
    uploaded: list[str] = field(default_factory=list)
    skipped: list[str] = field(default_factory=list)
    failed: list[dict[str, str]] = field(default_factory=list)
    offline: bool = False
    stopped: str | None = None


def run(
    home: Path, item_ids_or_items: Iterable[str | dict], *, api: Api, now=_now
) -> SyncResult:
    """Sync items under the caller's home lock and configured run log."""
    result = SyncResult()
    connection = None
    with ExitStack() as stack:
        for entry in item_ids_or_items:
            if isinstance(entry, str):
                if connection is None:
                    connection = stack.enter_context(closing(db.connect(db_path(home))))
                item = queue.item_json(home, queue.get_row(connection, entry))
            else:
                item = entry
            episode_id = item["id"]
            try:
                outcome = sync_item(api, home, item, now=now)
            except Offline:
                result.offline = True
                runlog.write("sync_offline", item=episode_id)
                break
            except ApiError as error:
                result.failed.append({"id": episode_id, "error": error.code})
                if error.stop:
                    result.stopped = error.code
                    break
            else:
                (result.uploaded if outcome == "uploaded" else result.skipped).append(
                    episode_id
                )
    return result
