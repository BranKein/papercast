import hashlib
from datetime import UTC, datetime
from urllib.parse import parse_qs, urlsplit

import pytest
from conftest import publish, upsert

PROGRESS = {
    "position_s": 104.25,
    "duration_s": 100.5,
    "state": "in_progress",
    "updated_at": "2026-12-10T10:02:00.123456+09:00",
    "device_id": "local-device",
}


def test_episode_is_hidden_until_audio_is_verified(api, account, worker, svc):
    path = {"id": "episode-123"}
    token = account["access"]
    upsert(api, worker)
    publish(api, svc, worker, "script", b"Script")
    assert api("GET /episodes", token=token) == (200, {"items": [], "next_cursor": None})
    assert api("GET /episodes/{id}", token=token, path=path)[0] == 404
    assert api("GET /episodes/{id}/script", token=token, path=path)[0] == 404
    assert api("GET /episodes/{id}/progress", token=token, path=path)[0] == 404

    publish(api, svc, worker)
    status, detail = api("GET /episodes/{id}", token=token, path=path)
    assert status == 200
    assert (detail["has_script"], detail["has_timings"]) == (True, False)
    assert detail["listening"] is None
    assert api("GET /episodes/{id}/progress", token=token, path=path) == (
        200,
        {"progress": None},
    )


def test_audio_only_import_omits_subtitles_and_uses_signed_get(api, account, playable, svc):
    token = account["access"]
    status, detail = api("GET /episodes/{id}", token=token, path=playable)
    assert status == 200
    assert detail["imported"] is True
    assert detail["has_script"] is detail["has_timings"] is False
    assert detail["year"] is detail["venue"] is None
    assert api("GET /episodes/{id}/script", token=token, path=playable)[0] == 404
    assert api("GET /episodes/{id}/timings", token=token, path=playable)[0] == 404
    assert api("GET /episodes/{id}/audio", token=token, path=playable)[0] == 400
    before = datetime.now(UTC)
    for mode in ("stream", "download"):
        status, audio = api(
            "GET /episodes/{id}/audio", token=token, path=playable, query={"mode": mode}
        )
        assert status == 200
        assert audio["sha256"] == hashlib.sha256(b"example audio").hexdigest()
        assert audio["size"] == len(b"example audio")
        assert 899 <= (datetime.fromisoformat(audio["expires_at"]) - before).total_seconds() <= 902
        url = urlsplit(audio["url"])
        params = parse_qs(url.query)
        assert url.scheme == "https"
        assert url.path.endswith(f"/u/{account['sub']}/episodes/episode-123/episode.m4a")
        assert params["X-Amz-Expires"] == ["900"]
        assert params["X-Amz-SignedHeaders"] == ["host"]
        assert params["versionId"]
        if mode == "download":
            assert params["response-content-disposition"] == ['attachment; filename="episode.m4a"']
        else:
            assert "response-content-disposition" not in params
    audits = svc.store.page(account["sub"], "AUDIT#", {})[0]
    assert [item["count"] for item in audits if item["kind"] == "audio_downloads"] == [1]


def test_verified_subtitles_have_their_own_signed_get_urls(api, account, playable, worker, svc):
    token = account["access"]
    for kind, filename, data in (
        ("script", "script.md", b"# Script"),
        ("timings", "timings.json", b"[]"),
    ):
        publish(api, svc, worker, kind, data)
        status, file = api(f"GET /episodes/{{id}}/{kind}", token=token, path=playable)
        assert status == 200
        assert set(file) == {"url", "expires_at"}
        url = urlsplit(file["url"])
        assert url.path.endswith(f"/u/{account['sub']}/episodes/episode-123/{filename}")
        params = parse_qs(url.query)
        assert params["X-Amz-Expires"] == ["900"]
        assert params["versionId"]
    status, detail = api("GET /episodes/{id}", token=token, path=playable)
    assert status == 200 and detail["has_script"] and detail["has_timings"]


def test_episode_list_fills_page_across_pending_rows(api, account, worker, svc):
    for episode in ("a", "b", "c", "d"):
        upsert(api, worker, episode)
    publish(api, svc, worker, episode="b")
    publish(api, svc, worker, episode="d")
    token = account["access"]
    status, first = api("GET /episodes", token=token, query={"limit": "1"})
    assert status == 200
    assert [row["id"] for row in first["items"]] == ["b"]
    assert first["next_cursor"]
    status, second = api("GET /episodes", token=token, query={"cursor": first["next_cursor"]})
    assert status == 200
    assert [row["id"] for row in second["items"]] == ["d"]
    assert second["next_cursor"] is None
    assert api("GET /episodes", token=token, query={"limit": "101"})[0] == 400


@pytest.mark.parametrize(
    ("operation", "query", "body"),
    [
        ("GET /episodes/{id}", None, None),
        ("GET /episodes/{id}/audio", {"mode": "stream"}, None),
        ("GET /episodes/{id}/script", None, None),
        ("GET /episodes/{id}/timings", None, None),
        ("GET /episodes/{id}/progress", None, None),
        ("PUT /episodes/{id}/progress", None, PROGRESS),
    ],
)
def test_episode_operations_are_user_scoped(api, playable, operation, query, body):
    _, bob = api("POST /auth/google", body={"id_token": "bob"})
    assert api(operation, path=playable, token=bob["access"], query=query, body=body)[0] == 404
    assert api("GET /episodes", token=bob["access"]) == (200, {"items": [], "next_cursor": None})


def test_progress_clamp_utc_and_older_write_conflict(api, account, playable):
    token, route = account["access"], "/episodes/{id}/progress"
    status, first = api(f"PUT {route}", token=token, path=playable, body=PROGRESS)
    assert status == 200
    assert first["applied"] is True
    saved = first["progress"]
    assert saved == {**PROGRESS, "position_s": 100.5, "updated_at": "2026-12-10T01:02:00.123456Z"}

    status, old = api(
        f"PUT {route}",
        token=token,
        path=playable,
        body={**PROGRESS, "position_s": 50, "updated_at": "2026-12-10T01:02:00.123455Z"},
    )
    assert status == 200
    assert old == {"applied": False, "progress": saved}
    status, same = api(
        f"PUT {route}",
        token=token,
        path=playable,
        body={**PROGRESS, "position_s": 80, "updated_at": saved["updated_at"], "state": "finished"},
    )
    assert status == 200
    assert same == {"applied": True, "progress": {**saved, "position_s": 80, "state": "finished"}}
    assert api(f"GET {route}", token=token, path=playable) == (200, {"progress": same["progress"]})
    status, listing = api("GET /episodes", token=token)
    assert status == 200
    listening = listing["items"][0]["listening"]
    assert listening == {k: v for k, v in same["progress"].items() if k != "device_id"}


@pytest.mark.parametrize(
    "invalid",
    [
        {"position_s": -1},
        {"position_s": True},
        {"duration_s": 0},
        {"state": "paused"},
        {"updated_at": "2026-12-10T01:02:00"},
        {"updated_at": "2026-12-10T01:02:00+12:99"},
        {"device_id": ""},
    ],
)
def test_progress_rejects_invalid_fields(api, account, playable, invalid):
    assert (
        api(
            "PUT /episodes/{id}/progress",
            token=account["access"],
            path=playable,
            body={**PROGRESS, **invalid},
        )[0]
        == 400
    )


def test_progress_accepts_zero_with_large_exponent(api, account, playable):
    status, result = api(
        "PUT /episodes/{id}/progress",
        token=account["access"],
        path=playable,
        raw=(
            '{"position_s":0e1000,"state":"in_progress",'
            '"updated_at":"2026-12-10T01:02:00Z","device_id":"local"}'
        ),
    )
    assert status == 200 and result["progress"]["position_s"] == 0
