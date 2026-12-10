import pytest

from papercast import lock, paths


def test_progress_for_imported_audio(invoke, home, tmp_path):
    audio = tmp_path / "episode.m4a"
    audio.write_bytes(b"test audio")
    item = invoke("import", "--title", "Imported", "--audio", str(audio))["item"]
    item_id = item["id"]
    assert item["listening"] is None
    with lock.acquire(paths.lock_path(home), {}):
        first = invoke("progress", item_id, "--position", "12.5")
    listening = first["item"]["listening"]
    assert first == {"item": {**item, "listening": listening}, "applied": True}
    assert listening == {
        "state": "in_progress",
        "position_s": 12.5,
        "duration_s": None,
        "updated_at": listening["updated_at"],
    }
    updated = invoke("progress", item_id, "--position", "40", "--duration", "60")
    assert updated["applied"] is True
    assert updated["item"]["listening"]["position_s"] == 40
    finished = invoke(
        "progress",
        item_id,
        "--position",
        "65",
        "--duration",
        "60",
        "--state",
        "finished",
    )
    assert finished["applied"] is True
    assert finished["item"]["listening"]["state"] == "finished"
    assert finished["item"]["listening"]["position_s"] == 60
    assert invoke("show", item_id)["item"] == finished["item"]
    assert invoke("list")["items"] == [finished["item"]]
    assert invoke("progress", item_id, "--reset") == {"item": item, "applied": True}
    assert invoke("progress", item_id, "--reset") == {"item": item, "applied": False}
    assert invoke("show", item_id)["item"]["listening"] is None


def test_progress_ignores_older_update(invoke):
    item_id = invoke("add", "2611.00001")["items"][0]["id"]
    latest = invoke(
        "progress", item_id, "--position", "15", "--updated-at", "2026-12-11T00:00:01Z"
    )
    assert latest["applied"] is True
    assert latest["item"]["listening"]["updated_at"] == "2026-12-11T00:00:01Z"
    assert invoke(
        "progress", item_id, "--position", "5", "--updated-at", "2026-12-11T00:00:00Z"
    ) == {**latest, "applied": False}


@pytest.mark.parametrize("options", [("--position", "0"), ("--reset",)])
def test_progress_unknown_item(invoke, options):
    assert (
        invoke("progress", "unknown", *options, exit_code=3)["error"]["code"]
        == "not_found"
    )


@pytest.mark.parametrize(
    "options",
    [
        (),
        ("--position", "-1"),
        ("--position", "nan"),
        ("--position", "1", "--duration", "0"),
        ("--position", "1", "--state", "never_played"),
        ("--position", "1", "--updated-at", "invalid"),
        ("--position", "1", "--reset"),
        ("--reset", "--duration", "1"),
    ],
)
def test_progress_invalid_options(invoke, options):
    item_id = invoke("add", "2611.00001")["items"][0]["id"]
    assert (
        invoke("progress", item_id, *options, exit_code=2)["error"]["code"] == "usage"
    )
