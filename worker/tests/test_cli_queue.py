import json
from contextlib import closing

import pytest
from test_cli_tick import configure
from test_fetcher import TEXT
from test_stage_review import VALID

from papercast import cli, db, lock, paths, queue
from papercast.engines.fake import FakeEngine


def write_stages(home, item_id, **stages):
    with closing(db.connect(paths.db_path(home))) as connection, connection:
        connection.execute(
            "UPDATE items SET stages = ? WHERE id = ?", (json.dumps(stages), item_id)
        )


def test_add_deduplication_and_target_escalation(home, invoke):
    home.mkdir()
    paths.config_path(home).write_text('default_target = "script"\n', encoding="utf-8")
    ref = "2611.00001"
    data = invoke("add", ref, "--note", "Later")
    added = data["items"][0]
    assert data["created"] == [True]
    assert added["source"] == {"kind": "arxiv", "ref": ref}
    assert added["note"] == "Later"
    assert (added["target"], added["tier"], added["position"]) == ("script", 1, 1.0)
    assert all(stage == {"state": "pending"} for stage in added["stages"].values())

    lowered = invoke("add", f"arXiv:{ref}v2", "--target", "review", "--now")
    assert lowered == {"items": [added], "created": [False]}
    raised = invoke("add", f"https://arxiv.org/abs/{ref}", "--target", "audio")
    assert raised["created"] == [False]
    assert raised["items"][0]["target"] == "audio"
    assert invoke("list")["total"] == 1


def test_add_pdf_defaults_title_to_file_name(home, tmp_path, invoke):
    paper = tmp_path / "What Do We See  in Them?.pdf"
    paper.write_bytes(b"%PDF-title")
    item = invoke("add", str(paper))["items"][0]
    assert item["id"].startswith("pdf-")
    assert item["title"] == "What Do We See in Them?"


def test_add_copies_pdf_and_show_exposes_files(home, tmp_path, invoke):
    paper = tmp_path / "example.pdf"
    paper.write_bytes(b"%PDF-example")
    item = invoke("add", str(paper), "--now")["items"][0]
    assert item["tier"] == 0
    assert item["stages"]["fetch"] == {"state": "done"}
    library = f"library/{item['id']}"
    assert item["files"] == {
        "pdf": f"{library}/paper.pdf",
        "review": None,
        "script": None,
        "audio": None,
        "timings": None,
    }
    assert (home / item["files"]["pdf"]).read_bytes() == paper.read_bytes()
    paper.unlink()
    for file in ("review.md", "script.json", "episode.m4a", "timings.json"):
        (home / library / file).touch()
    data = invoke("show", item["id"])
    assert data["runs"] == []
    assert data["item"]["files"] == {
        "pdf": f"{library}/paper.pdf",
        "review": f"{library}/review.md",
        "script": f"{library}/script.json",
        "audio": f"{library}/episode.m4a",
        "timings": f"{library}/timings.json",
    }


def test_add_reports_errors_and_keeps_successes(invoke):
    data = invoke("add", "2611.00001", "missing.pdf", "2611.00002", exit_code=1)
    assert data["error"]["code"] == "error"
    assert data["data"]["created"] == [True, True]
    assert [item["id"] for item in data["data"]["items"]] == [
        "arxiv-2611.00001",
        "arxiv-2611.00002",
    ]
    assert data["data"]["errors"] == [
        {
            "ref": "missing.pdf",
            "code": "error",
            "message": "Expected an arXiv ID, DOI, PDF file, or HTTP(S) URL",
        }
    ]
    assert invoke("list")["total"] == 2


def test_list_filters_limits_and_sorts(home, invoke):
    first, second = invoke("add", "2611.00001", "2611.00002")["items"]
    priority = invoke("add", "2611.00003", "--tier", "0", "--target", "audio")["items"][
        0
    ]
    write_stages(home, first["id"], fetch={"state": "failed", "error": "pdf_required"})
    assert [item["id"] for item in invoke("list")["items"]] == [
        priority["id"],
        first["id"],
        second["id"],
    ]
    data = invoke("list", "--status", "queued", "--limit", "1")
    assert data["total"] == 2
    assert data["items"] == [priority]
    assert invoke("list", "--status", "queued", "--target", "review") == {
        "items": [second],
        "total": 1,
    }
    assert invoke("list", "--limit", "0") == {"items": [], "total": 3}


def test_move_top_after_and_tier(invoke):
    first, second = [
        item["id"]
        for item in invoke("add", "2611.00001", "2611.00002", "--now")["items"]
    ]
    third = invoke("add", "2611.00003")["items"][0]["id"]

    assert invoke("move", third, "--top")["item"]["tier"] == 0
    assert [item["id"] for item in invoke("list")["items"]] == [third, first, second]

    invoke("move", third, "--after", first)
    items = invoke("list")["items"]
    assert [item["id"] for item in items] == [first, third, second]
    assert items[0]["position"] < items[1]["position"] < items[2]["position"]

    assert invoke("move", third, "--tier", "2")["item"]["tier"] == 2
    assert [item["id"] for item in invoke("list")["items"]] == [first, second, third]
    assert invoke("move", third, "--after", first)["item"]["tier"] == 0


def test_target_keeps_completed_stages_and_requeues_newly_required_stage(home, invoke):
    item_id = invoke("add", "2611.00001", "--target", "audio")["items"][0]["id"]
    done = {"state": "done"}
    write_stages(
        home, item_id, fetch=done, review=done, script=done, audio={"state": "failed"}
    )
    directory = paths.library_dir(home) / item_id
    directory.mkdir(parents=True)
    (directory / "script.md").touch()

    lowered = invoke("target", item_id, "review")["item"]
    assert lowered["status"] == "ready"
    assert lowered["stages"]["audio"] == {"state": "failed"}
    assert lowered["files"]["script"] == f"library/{item_id}/script.md"
    raised = invoke("target", item_id, "audio")["item"]
    assert raised["status"] == "in_progress"
    assert raised["stages"] == {
        "fetch": done,
        "review": done,
        "script": done,
        "audio": {"state": "pending", "attempts": 0},
    }


def test_edit_returns_updated_item(invoke):
    item = invoke("add", "2611.00001")["items"][0]
    edited = invoke(
        "edit",
        item["id"],
        "--title",
        "New title",
        "--authors",
        "Ada; ; Bora",
        "--year",
        "2024",
        "--venue",
        "ICML",
    )["item"]
    assert edited == {
        **item,
        "title": "New title",
        "authors": ["Ada", "Bora"],
        "year": 2024,
        "venue": "ICML",
        "updated_at": edited["updated_at"],
    }
    assert invoke("show", item["id"])["item"] == edited
    cleared = invoke("edit", item["id"], "--authors", "", "--venue", "")["item"]
    assert (cleared["authors"], cleared["venue"]) == ([], None)


@pytest.mark.parametrize(
    "options", [(), ("--title", " "), ("--year", "3000"), ("--year", "unknown")]
)
def test_edit_rejects_invalid_options(invoke, options):
    item_id = invoke("add", "2611.00001")["items"][0]["id"]
    assert invoke("edit", item_id, *options, exit_code=2)["error"]["code"] == "usage"


def test_retry_targets_named_or_first_failed_stage(home, invoke):
    item_id = invoke("add", "2611.00001", "--target", "audio")["items"][0]["id"]
    write_stages(
        home,
        item_id,
        fetch={"state": "failed", "attempts": 1, "error": "pdf_required"},
        review={
            "state": "pending",
            "attempts": 2,
            "error": "usage_low",
            "resets_at": "later",
        },
        script={"state": "failed", "attempts": 3, "error": "Script failed"},
    )
    pending = {"state": "pending", "attempts": 0}
    item = invoke("retry", item_id)["item"]
    assert item["stages"]["fetch"] == pending
    review = item["stages"]["review"]
    assert review["state"] == "pending"
    assert review["error"] == "usage_low"
    assert (
        invoke("retry", item_id, "--stage", "script")["item"]["stages"]["script"]
        == pending
    )
    item = invoke("retry", item_id)["item"]
    assert item["stages"]["review"] == review
    assert invoke("retry", item_id, "--stage", "review")["item"] == item
    assert item["status"] == "queued"
    assert invoke("retry", item_id)["item"] == item
    assert invoke("retry", item_id, "--stage", "audio")["item"] == item


def test_remove_rejects_worker_lock_and_preserves_or_deletes_files(
    home, tmp_path, invoke
):
    paper = tmp_path / "example.pdf"
    paper.write_bytes(b"%PDF-example")
    item = invoke("add", str(paper))["items"][0]
    item_id = item["id"]
    copy = home / item["files"]["pdf"]
    holder = {"pid": 121, "run_id": "test", "trigger": "manual", "started_at": "now"}
    with lock.acquire(paths.lock_path(home), holder):
        assert (
            invoke("remove", item_id, "--delete-files", exit_code=4)["error"]["code"]
            == "busy"
        )
    assert copy.is_file()
    assert invoke("show", item_id)["item"] == item
    assert invoke("remove", item_id) == {"removed": item_id, "files_deleted": False}
    assert copy.is_file()
    assert invoke("add", str(paper))["created"] == [True]
    assert invoke("remove", item_id, "--delete-files") == {
        "removed": item_id,
        "files_deleted": True,
    }
    assert not copy.parent.exists()


def test_timings_reports_counts_and_uses_worker_lock(home, invoke, rendered_episode):
    restored = rendered_episode() / "timings.json"
    restored.unlink()
    skipped = rendered_episode("2611.00002") / "timings.json"
    skipped.unlink()
    (skipped.parent / "audio_cache" / "legacy" / "000.wav").unlink()

    with lock.acquire(paths.lock_path(home), {}):
        assert invoke("timings", exit_code=4)["error"]["code"] == "busy"
    assert not restored.exists()
    assert invoke("timings") == {"written": 1, "skipped": 1}
    assert restored.is_file()
    assert not skipped.exists()


@pytest.mark.parametrize(
    "args",
    [
        ("show", "missing"),
        ("move", "missing", "--top"),
        ("move", "arxiv-2611.00001", "--after", "missing"),
        ("target", "missing", "review"),
        ("edit", "missing", "--year", "2024"),
        ("retry", "missing"),
        ("remove", "missing"),
    ],
)
def test_missing_item_returns_not_found(invoke, args):
    invoke("add", "2611.00001")
    assert invoke(*args, exit_code=3)["error"] == {
        "code": "not_found",
        "message": "item missing does not exist",
    }


def test_status_counts_actual_item_states(home, invoke):
    refs = ("2611.00001", "2611.00002", "2611.00003", "2611.00004", "2611.00005")
    _, running, ready, missing_pdf, failed = [
        item["id"] for item in invoke("add", *refs)["items"]
    ]
    done = {"state": "done"}
    write_stages(home, running, fetch=done, review={"state": "running"})
    write_stages(home, ready, fetch=done, review=done)
    write_stages(home, missing_pdf, fetch={"state": "failed", "error": "pdf_required"})
    write_stages(home, failed, fetch=done, review={"state": "failed"})
    assert invoke("status")["queue"] == {
        "queued": 1,
        "in_progress": 1,
        "ready": 1,
        "failed": 2,
    }


def test_metadata_backfills_only_items_without_any(home, invoke, monkeypatch):
    from urllib.error import URLError

    from papercast import cli, fetcher

    monkeypatch.setattr(cli, "_METADATA_DELAY_S", 0)
    ids = [invoke("add", ref)["items"][0]["id"] for ref in ("2611.00001", "2611.00002")]
    done = invoke("add", "2611.00003")["items"][0]["id"]
    invoke("edit", done, "--year", "2020")
    invoke("add", "https://example.test/a.pdf")

    def fake(item, *, opener=None):
        if item["source"]["ref"] == "2611.00002":
            raise URLError("down")
        return {"authors": ("Ada",), "year": 2024}

    monkeypatch.setattr(fetcher, "metadata", fake)
    assert invoke("metadata") == {"checked": 2, "updated": 1, "failed": 1}
    shown = invoke("show", ids[0])["item"]
    assert (shown["authors"], shown["year"], shown["venue"]) == (["Ada"], 2024, None)
    assert invoke("show", done)["item"]["year"] == 2020
    # An id is checked even when other values exist, but only empty ones are filled.
    assert invoke("metadata", done) == {"checked": 1, "updated": 1, "failed": 0}
    assert invoke("show", done)["item"]["year"] == 2020
    assert invoke("metadata", "missing", exit_code=3)["error"]["code"] == "not_found"


def test_remake_script_resets_downstream_and_preserves_files(home, invoke):
    item = invoke("add", "2611.00001", "--target", "audio", "--now")["items"][0]
    item_id = item["id"]
    review = {"state": "done", "engine": "claude", "model": "opus"}
    write_stages(
        home,
        item_id,
        fetch={"state": "done"},
        review=review,
        script={"state": "done", "attempts": 2, "engine": "codex", "models": {}},
        audio={"state": "done"},
    )
    directory = paths.library_dir(home) / item_id
    directory.mkdir(parents=True)
    for name in ("review.md", "script.json", "episode.m4a"):
        (directory / name).write_bytes(b"previous")
    result = invoke("remake", item_id, "--from", "script", "--script-model", "")["item"]

    assert result["stages"] == {
        "fetch": {"state": "done"},
        "review": review,
        "script": {
            "state": "pending",
            "attempts": 0,
            "override": {"engine": None, "model": ""},
        },
        "audio": {"state": "pending", "attempts": 0},
    }
    for key in ("tier", "position", "target"):
        assert result[key] == item[key]
    for name in ("review.md", "script.json", "episode.m4a"):
        assert (directory / name).read_bytes() == b"previous"


def test_remake_review_accepts_overrides_and_replaces_old_ones(invoke):
    item_id = invoke("add", "2611.00001")["items"][0]["id"]
    options = (
        "--review-engine",
        "codex",
        "--review-model",
        "gpt-6.2-sol",
        "--script-engine",
        "fake",
    )
    result = invoke("remake", item_id, "--from", "review", *options)["item"]["stages"]

    assert result["review"]["override"] == {"engine": "codex", "model": "gpt-6.2-sol"}
    assert result["script"]["override"] == {"engine": "fake", "model": None}
    remade = invoke("remake", item_id, "--from", "review")["item"]["stages"]
    for stage in ("review", "script", "audio"):
        assert remade[stage] == {"state": "pending", "attempts": 0}


@pytest.mark.parametrize(
    ("stage", "option", "value"),
    [
        ("audio", "--review-engine", "codex"),
        ("audio", "--script-model", "some-model"),
        ("script", "--review-model", "some-model"),
        ("script", "--script-engine", "unknown"),
        ("review", "--review-model", "model with spaces"),
        ("review", "--review-model", "x" * 101),
        ("fetch", "--review-engine", "claude"),
    ],
)
def test_remake_rejects_invalid_options(invoke, stage, option, value):
    invoke("remake", "unknown", "--from", stage, option, value, exit_code=2)


def test_remake_missing_item(invoke):
    invoke("remake", "unknown", "--from", "audio", exit_code=3)


def test_remake_rejects_running_item(home, invoke):
    item_id = invoke("add", "2611.00001")["items"][0]["id"]
    write_stages(home, item_id, fetch={"state": "running"})
    invoke("remake", item_id, "--from", "audio", exit_code=4)
    assert invoke("show", item_id)["item"]["stages"]["fetch"] == {"state": "running"}


def test_remake_rejects_imported_stage_in_reset_range(home, invoke):
    item_id = invoke("add", "2611.00001")["items"][0]["id"]
    write_stages(home, item_id, audio={"state": "done", "imported": True})
    response = invoke("remake", item_id, "--from", "script", exit_code=2)
    assert response["error"]["message"] == "imported stage cannot be remade"


def test_remake_raises_target_and_allows_imported_prerequisite(home, invoke):
    item_id = invoke("add", "2611.00001", "--target", "review")["items"][0]["id"]
    write_stages(home, item_id, review={"state": "done", "imported": True})
    result = invoke("remake", item_id, "--from", "script")["item"]
    assert result["target"] == "script"
    assert result["stages"]["review"] == {"state": "done", "imported": True}


@pytest.fixture
def remake_source(home, invoke):
    item = invoke(
        "add", "2611.00001", "--target", "review", "--now", "--note", "Later"
    )["items"][0]
    item_id = item["id"]
    invoke(
        "edit",
        item_id,
        "--title",
        "Paper",
        "--authors",
        "A; B",
        "--year",
        "2024",
        "--venue",
        "ICML",
    )
    invoke("progress", item_id, "--state", "finished", "--position", "10")
    write_stages(
        home,
        item_id,
        fetch={"state": "done", "attempts": 3},
        review={"state": "done", "imported": True, "attempts": 2, "override": {}},
        script={"state": "done"},
        audio={"state": "running"},
    )
    directory = paths.library_dir(home) / item_id
    directory.mkdir(parents=True)
    for name in (
        "paper.pdf",
        "review.md",
        "script.json",
        "script.md",
        "episode.m4a",
        "timings.json",
        "sync.json",
    ):
        (directory / name).write_text(name, encoding="utf-8")
    (directory / "paper.txt").write_text(TEXT, encoding="utf-8")
    return item_id, directory


def test_remake_script_as_new_copies_only_prerequisites(home, invoke, remake_source):
    item_id, source = remake_source
    initial = invoke("show", item_id)
    original_files = {path.name: path.read_bytes() for path in source.iterdir()}
    other = invoke("add", "2611.00002", "--now")["items"][0]

    result = invoke("remake", item_id, "--from", "script", "--as-new")["item"]

    assert result["id"] == f"{item_id}-v2"
    assert result["target"] == "script"
    assert result["position"] == other["position"] + 1
    for key in ("title", "authors", "year", "venue", "source", "note", "tier"):
        assert result[key] == initial["item"][key]
    assert initial["item"]["listening"]["state"] == "finished"
    assert result["listening"] is None
    assert result["stages"] == {
        "fetch": {"state": "done"},
        "review": {"state": "done", "imported": True},
        "script": {"state": "pending", "attempts": 0},
        "audio": {"state": "pending", "attempts": 0},
    }
    assert invoke("show", item_id) == initial
    assert {path.name: path.read_bytes() for path in source.iterdir()} == original_files
    directory = paths.library_dir(home) / result["id"]
    assert {path.name: path.read_bytes() for path in directory.iterdir()} == {
        name: original_files[name] for name in ("paper.pdf", "paper.txt", "review.md")
    }


@pytest.mark.parametrize("use_versioned_source", [False, True])
def test_remake_review_as_new_increments_version(
    home, invoke, remake_source, use_versioned_source
):
    item_id, source = remake_source
    write_stages(home, item_id, fetch={"state": "done", "skipped": True})
    (source / "paper.pdf").unlink()

    args = ("--from", "review", "--as-new", "--review-engine", "codex")
    first = invoke("remake", item_id, *args)["item"]
    assert first["id"] == f"{item_id}-v2"
    assert first["stages"]["fetch"] == {"state": "done", "skipped": True}
    assert first["stages"]["review"]["override"] == {"engine": "codex", "model": None}
    assert first["files"]["review"] is None
    assert first["files"]["pdf"] is None
    second = invoke("remake", first["id"] if use_versioned_source else item_id, *args)
    assert second["item"]["id"] == f"{item_id}-v3"
    (source.parent / f"{item_id}-v4").mkdir()
    assert invoke("remake", item_id, *args)["item"]["id"] == f"{item_id}-v5"


@pytest.mark.parametrize(
    ("stage", "stages", "options", "message"),
    [
        ("review", {}, (), "fetch must be done"),
        ("script", {"fetch": {"state": "done"}}, (), "review must be done"),
        (
            "review",
            {"fetch": {"state": "done"}, "review": {"state": "done", "imported": True}},
            (),
            "imported stage cannot be remade",
        ),
        ("audio", {}, (), "must start at review or script"),
        (
            "review",
            {},
            ("--review-model", "model with spaces"),
            "Invalid --review-model",
        ),
        ("script", {}, ("--review-engine", "codex"), "require remaking review"),
    ],
)
def test_remake_as_new_usage_errors(home, invoke, stage, stages, options, message):
    item_id = invoke("add", "2611.00001")["items"][0]["id"]
    write_stages(home, item_id, **stages)
    response = invoke(
        "remake", item_id, "--from", stage, "--as-new", *options, exit_code=2
    )
    assert message in response["error"]["message"]
    assert invoke("list")["total"] == 1


def test_remake_as_new_missing_item(invoke):
    invoke("remake", "unknown", "--from", "review", "--as-new", exit_code=3)


@pytest.mark.parametrize(
    ("filename", "message"),
    [("paper.txt", "paper text missing"), ("review.md", "review missing")],
)
def test_remake_as_new_missing_artifact(invoke, remake_source, filename, message):
    item_id, source = remake_source
    (source / filename).unlink()
    result = invoke("remake", item_id, "--from", "script", "--as-new", exit_code=2)
    assert result["error"]["message"] == message
    assert invoke("list")["total"] == 1


def test_remake_as_new_rolls_back_copy_failure(
    home, invoke, remake_source, monkeypatch
):
    item_id, source = remake_source
    copyfile = queue.shutil.copyfile

    def fail_on_review(src, dest):
        if src.name == "review.md":
            raise OSError("copy failed")
        return copyfile(src, dest)

    monkeypatch.setattr(queue.shutil, "copyfile", fail_on_review)
    with (
        closing(db.connect(paths.db_path(home))) as connection,
        pytest.raises(OSError, match="copy failed"),
    ):
        queue.remake_as_new(connection, home, item_id, "script", {})
    assert invoke("list")["total"] == 1
    assert sorted(source.parent.iterdir()) == [source]


def test_remake_as_new_run_completes_review(home, invoke, remake_source, monkeypatch):
    item_id, _ = remake_source
    write_stages(home, item_id, fetch={"state": "done"}, review={"state": "done"})
    configure(home)
    engine = FakeEngine({"review": VALID})
    monkeypatch.setattr(
        cli,
        "_runtime",
        lambda: {
            "installed": lambda _: True,
            "read_usage": lambda _: None,
            "get_engine": lambda _: engine,
        },
    )
    monkeypatch.delenv("ANTHROPIC_API_KEY", raising=False)

    item = invoke("remake", item_id, "--from", "review", "--as-new")["item"]
    result = invoke("run", "--item", item["id"])
    assert result["items"] == [
        {"item": item["id"], "stages_done": ["review"], "status": "ready"}
    ]
    done = invoke("show", item["id"])["item"]
    assert done["stages"]["review"]["state"] == "done"
    assert (home / done["files"]["review"]).is_file()
