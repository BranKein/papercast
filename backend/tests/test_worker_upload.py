import hashlib
from datetime import UTC, datetime
from urllib.parse import parse_qs, unquote, urlsplit

import pytest
from botocore.exceptions import ClientError
from conftest import METADATA, finish, publish, put_pending, register_worker, sign_upload, upsert

from papercast_backend.storage import episode_key, user_key

ARTIFACT_ROUTE = "POST /worker/episodes/{id}/artifacts"
DECLARATION = {"kind": "audio", "sha256": "0" * 64, "size": 13, "content_type": "audio/mp4"}


def test_signed_put_pins_content_size_and_sha256(api, account, worker):
    episode = "doi-10.1145_3411764.3445518"
    upsert(api, worker, episode)
    before = datetime.now(UTC)
    upload = sign_upload(api, worker, episode=episode)
    assert 599 <= (datetime.fromisoformat(upload["expires_at"]) - before).total_seconds() <= 602
    url = urlsplit(upload["url"])
    assert url.scheme == "https"
    expected = f"/u/{account['sub']}/uploads/episodes/{upload['upload_id']}/episode.m4a"
    assert unquote(url.path).endswith(expected)
    params = parse_qs(url.query)
    assert params["X-Amz-Expires"] == ["600"]
    assert params["X-Amz-SignedHeaders"] == [
        "content-length;content-type;host;x-amz-checksum-sha256"
    ]
    assert upload["headers"] == {
        "Content-Type": "audio/mp4",
        "Content-Length": str(len(b"example audio")),
        "x-amz-checksum-sha256": "cYLALFlnxkx+1XTkJSaqD2pjXwXmMUGJEFUCjNqiYHo=",
    }


@pytest.mark.parametrize(
    "invalid",
    [
        {"kind": "video"},
        {"content_type": "application/octet-stream"},
        {"size": 0},
        {"size": 256 * 1024 * 1024 + 1},
        {"kind": "script", "content_type": "text/markdown", "size": 2 * 1024 * 1024 + 1},
        {"kind": "timings", "content_type": "application/json", "size": 4 * 1024 * 1024 + 1},
        {"sha256": "F" * 64},
        {"object_key": "/u/bob/other-file"},
    ],
)
def test_upload_rejects_invalid_declaration(api, worker, invalid):
    upsert(api, worker)
    assert (
        api(
            ARTIFACT_ROUTE,
            token=worker["access"],
            path={"id": "episode-123"},
            body={**DECLARATION, **invalid},
        )[0]
        == 400
    )


def test_upload_binds_owner_device_episode_and_kind(api, svc, account, worker):
    upsert(api, worker)
    other_worker = register_worker(api, account)
    _, bob = api("POST /auth/google", body={"id_token": "bob"})
    bob_worker = register_worker(api, bob)
    assert (
        api(
            ARTIFACT_ROUTE, token=bob_worker["access"], path={"id": "episode-123"}, body=DECLARATION
        )[0]
        == 404
    )
    upload = sign_upload(api, worker)
    assert finish(api, worker, upload)[0] == 404
    put_pending(svc, upload, b"example audio")
    assert finish(api, other_worker, upload)[0] == 404
    assert finish(api, bob_worker, upload)[0] == 404
    assert finish(api, worker, upload, "script")[0] == 404
    assert finish(api, worker, upload, episode="other")[0] == 404
    assert finish(api, worker, upload) == (204, None)


@pytest.mark.parametrize("bad_data", [b"shorter", b"corrupt bytes"])
def test_completion_rejects_size_or_checksum_and_deletes_pending_version(
    api,
    svc,
    account,
    worker,
    bad_data,
):
    upsert(api, worker)
    expected = b"example audio"
    upload = sign_upload(api, worker, data=expected)
    put_pending(svc, upload, bad_data)
    pending = svc.store.get(user_key(account["sub"], f"UPLOAD#{upload['upload_id']}"))
    for _ in range(2):
        status, failure = finish(api, worker, upload)
        assert status == 422 and failure["error"]["code"] == "checksum_mismatch"

    rejected = svc.store.get(user_key(account["sub"], pending["SK"]))
    with pytest.raises(ClientError) as missing:
        svc.s3.head_object(
            Bucket=svc.bucket, Key=pending["key"], VersionId=rejected["rejected_version"]
        )
    assert missing.value.response["ResponseMetadata"]["HTTPStatusCode"] == 404
    assert api("GET /episodes", token=account["access"])[1] == {"items": [], "next_cursor": None}
    audits = svc.store.page(account["sub"], "AUDIT#", {})[0]
    failures = [item for item in audits if item["kind"] == "artifact_rejected"]
    assert len(failures) == 1
    assert failures[0]["device_id"] == worker["device_id"]
    assert failures[0]["summary"]["upload_id"] == upload["upload_id"]


def test_reupload_retry_cannot_change_published_version(api, svc, account, worker):
    upsert(api, worker)
    first = publish(api, svc, worker)
    route = "GET /episodes/{id}/audio"
    options = {
        "token": account["access"],
        "path": {"id": "episode-123"},
        "query": {"mode": "stream"},
    }
    original = api(route, **options)[1]
    second = sign_upload(api, worker, data=b"new version")
    put_pending(svc, second, b"new version")
    assert api(route, **options)[1]["sha256"] == original["sha256"]
    assert finish(api, worker, second) == (204, None)
    put_pending(svc, second, b"forged data")
    assert finish(api, worker, second) == (204, None)
    assert finish(api, worker, first) == (204, None)

    current = api(route, **options)[1]
    current_version = parse_qs(urlsplit(current["url"]).query)["versionId"][0]
    old_version = parse_qs(urlsplit(original["url"]).query)["versionId"][0]
    assert current_version != old_version
    assert current["sha256"] == hashlib.sha256(b"new version").hexdigest()
    published = svc.store.get(episode_key(account["sub"], "episode-123"))["artifacts"]["audio"]
    for version, expected in ((current_version, b"new version"), (old_version, b"example audio")):
        result = svc.s3.get_object(Bucket=svc.bucket, Key=published["key"], VersionId=version)
        with result["Body"] as data:
            assert data.read() == expected
    audits = svc.store.page(account["sub"], "AUDIT#", {})[0]
    assert len([item for item in audits if item["kind"] == "artifact_verified"]) == 2


def test_copy_uses_the_pending_version_checked_by_head(api, svc, account, worker, monkeypatch):
    upsert(api, worker)
    upload = sign_upload(api, worker)
    seen_version = put_pending(svc, upload, b"example audio")["VersionId"]
    copy = svc.s3.copy_object

    def overwrite_pending_then_copy(**params):
        put_pending(svc, upload, b"corrupt bytes")
        assert params["CopySource"]["VersionId"] == seen_version
        return copy(**params)

    monkeypatch.setattr(svc.s3, "copy_object", overwrite_pending_then_copy)
    assert finish(api, worker, upload) == (204, None)
    published = svc.store.get(episode_key(account["sub"], "episode-123"))["artifacts"]["audio"]
    result = svc.s3.get_object(
        Bucket=svc.bucket, Key=published["key"], VersionId=published["version_id"]
    )
    with result["Body"] as data:
        assert data.read() == b"example audio"


def test_upsert_is_idempotent_and_preserves_audio_and_progress(api, worker, account, playable):
    token = account["access"]
    progress = {
        "position_s": 10.5,
        "state": "in_progress",
        "updated_at": METADATA["created_at"],
        "device_id": "test-device",
    }
    assert api("PUT /episodes/{id}/progress", token=token, path=playable, body=progress)[0] == 200
    for _ in range(2):
        upsert(api, worker, title="Edited", year=2026)
    status, listing = api("GET /episodes", token=token)
    assert status == 200 and len(listing["items"]) == 1
    row = listing["items"][0]
    assert (
        row["title"] == "Edited" and row["year"] == 2026 and row["listening"]["position_s"] == 10.5
    )
    assert (
        api("GET /episodes/{id}/audio", token=token, path=playable, query={"mode": "stream"})[0]
        == 200
    )
    assert (
        api("PUT /worker/episodes/{id}", token=worker["access"], path={"id": ".."}, body=METADATA)[
            0
        ]
        == 400
    )


def test_expired_upload_is_rejected_even_if_pending_object_exists(api, svc, account, worker):
    upsert(api, worker)
    upload = sign_upload(api, worker)
    put_pending(svc, upload, b"example audio")
    svc.store.table.update_item(
        Key=user_key(account["sub"], f"UPLOAD#{upload['upload_id']}"),
        UpdateExpression="SET finish_by = :expired",
        ExpressionAttributeValues={":expired": 1},
    )
    assert finish(api, worker, upload)[0] == 404
