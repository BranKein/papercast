import json
import math
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
from threading import Barrier
from uuid import UUID

import pytest

from papercast import db, paths, queue


def test_edit_paper_metadata(home, monkeypatch):
    with closing(db.connect(paths.db_path(home))) as connection:
        item, _ = queue.add(
            connection, home, "2611.00001", target="review", tier=1, note=None
        )
        item_id = item["id"]
        assert (item["authors"], item["year"], item["venue"]) == ([], None, None)

        edited_at = "2026-12-10T02:00:00Z"
        monkeypatch.setattr(queue, "_now", lambda: edited_at)
        row = queue.edit(
            connection,
            item_id,
            title="Paper title",
            authors=[" Ada ", "", " 보라 ", "  "],
            year=2024,
            venue="ICML",
        )
        assert queue.item_json(home, row) == {
            **item,
            "title": "Paper title",
            "authors": ["Ada", "보라"],
            "year": 2024,
            "venue": "ICML",
            "updated_at": edited_at,
        }

        row = queue.edit(connection, item_id, venue="")
        assert (
            row["title"],
            json.loads(row["authors"]),
            row["year"],
            row["venue"],
        ) == ("Paper title", ["Ada", "보라"], 2024, None)


@pytest.mark.parametrize(
    ("fields", "message"),
    [({"year": 999}, "Year"), ({"year": 3000}, "Year"), ({"title": "  "}, "Title")],
)
def test_edit_rejects_invalid_metadata(home, fields, message):
    with closing(db.connect(paths.db_path(home))) as connection:
        item, _ = queue.add(
            connection, home, "2611.00001", target="review", tier=1, note=None
        )
        with pytest.raises(ValueError, match=message):
            queue.edit(connection, item["id"], venue="ICML", **fields)
        assert queue.item_json(home, queue.get_row(connection, item["id"])) == item


def test_edit_missing_item(home):
    with (
        closing(db.connect(paths.db_path(home))) as connection,
        pytest.raises(queue.ItemNotFound, match="missing"),
    ):
        queue.edit(connection, "missing", title="Paper title")


def test_listening_conflict_and_clear(home, monkeypatch):
    with closing(db.connect(paths.db_path(home))) as connection:
        item, _ = queue.add(
            connection, home, "2611.00001", target="audio", tier=1, note=None
        )
        item_id = item["id"]
        assert item["listening"] is None
        assert not (home / "device_id").exists()
        now = "2026-12-11T01:00:00.100000Z"
        monkeypatch.setattr(queue, "_now", lambda: now)
        first = queue.set_listening(
            connection, home, item_id, position_s=25, state="in_progress"
        )
        assert first["applied"] is True
        assert first["updated_at"] == now
        assert first["position_s"] == 25
        device = (home / "device_id").read_text(encoding="ascii")
        assert UUID(device).version == 4
        assert first["device_id"] == device

        older = queue.set_listening(
            connection,
            home,
            item_id,
            position_s=10,
            state="in_progress",
            updated_at="2026-12-11T10:00:00+09:00",
        )
        assert older == {**first, "applied": False}
        latest = queue.set_listening(
            connection,
            home,
            item_id,
            position_s=105,
            state="finished",
            duration_s=100,
            updated_at="2026-12-11T10:01:00+09:00",
        )
        assert latest["applied"] is True
        assert latest["device_id"] == device
        assert queue.item_json(home, queue.get_row(connection, item_id))[
            "listening"
        ] == {
            "state": "finished",
            "position_s": 100,
            "duration_s": 100,
            "updated_at": "2026-12-11T01:01:00Z",
        }
        assert queue.clear_listening(connection, item_id) is True
        assert queue.clear_listening(connection, item_id) is False
        assert (
            queue.item_json(home, queue.get_row(connection, item_id))["listening"]
            is None
        )


@pytest.mark.parametrize(
    ("fields", "message"),
    [
        ({"state": "never_played"}, "State"),
        ({"position_s": -1}, "Position"),
        ({"position_s": float("nan")}, "Position"),
        ({"position_s": float("inf")}, "Position"),
        ({"duration_s": 0}, "Duration"),
        ({"duration_s": -1}, "Duration"),
        ({"duration_s": float("inf")}, "Duration"),
        ({"duration_s": float("nan")}, "Duration"),
        ({"updated_at": "2026-12-11T01:00:00"}, "Updated at"),
    ],
)
def test_listening_validation(home, fields, message):
    with closing(db.connect(paths.db_path(home))) as connection:
        item, _ = queue.add(
            connection, home, "2611.00001", target="audio", tier=1, note=None
        )
        options = {"position_s": 0, "state": "in_progress", **fields}
        with pytest.raises(ValueError, match=message):
            queue.set_listening(connection, home, item["id"], **options)
        assert connection.execute("SELECT * FROM listening").fetchall() == []


def test_remove_cascades_to_listening(home):
    with closing(db.connect(paths.db_path(home))) as connection:
        item, _ = queue.add(
            connection, home, "2611.00001", target="audio", tier=1, note=None
        )
        queue.set_listening(
            connection, home, item["id"], position_s=0, state="in_progress"
        )
        queue.remove(connection, home, item["id"], delete_files=False)
        assert connection.execute("SELECT * FROM listening").fetchall() == []


def test_reset_running_preserves_attempts_and_other_states(home):
    with closing(db.connect(paths.db_path(home))) as connection:
        item, _ = queue.add(
            connection, home, "2611.00001", target="audio", tier=1, note=None
        )
        stages = {
            "fetch": {"state": "done"},
            "review": {"state": "failed", "attempts": 2, "error": "failed"},
            "script": {"state": "running", "attempts": 3, "engine": "fake"},
            "audio": {"state": "waiting_quota", "resets_at": "later"},
        }
        with connection:
            connection.execute(
                "UPDATE items SET stages = ?, updated_at = ? WHERE id = ?",
                (json.dumps(stages), "old", item["id"]),
            )
        assert queue.reset_running(connection) == 1
        row = queue.get_row(connection, item["id"])
        assert json.loads(row["stages"]) == {
            **stages,
            "script": {"state": "pending", "attempts": 3},
        }
        assert row["updated_at"] != "old"
        assert queue.reset_running(connection) == 0
        assert queue.get_row(connection, item["id"])["updated_at"] == row["updated_at"]


def test_reset_running_counts_stages_across_items(home):
    with closing(db.connect(paths.db_path(home))) as connection:
        items = [
            queue.add(connection, home, ref, target="audio", tier=1, note=None)[0]
            for ref in ("2611.00001", "2611.00002")
        ]
        for item in items:
            for stage in ("script", "audio"):
                queue.set_stage_result(connection, item["id"], stage, state="running")
        assert queue.reset_running(connection) == 4
        for item in items:
            stages = json.loads(queue.get_row(connection, item["id"])["stages"])
            assert stages["script"] == stages["audio"] == {"state": "pending"}


@pytest.mark.parametrize(
    ("target", "states", "status"),
    [
        ("review", (), "queued"),
        ("review", ("done",), "in_progress"),
        ("audio", ("done", "running"), "in_progress"),
        ("review", ("done", "done", "failed"), "ready"),
        ("audio", ("done", "done", "done"), "in_progress"),
        ("review", ("needs_pdf",), "blocked"),
        ("audio", ("done", "waiting_quota"), "blocked"),
        ("review", ("done", "failed"), "failed"),
    ],
)
def test_status_for_target(target, states, status):
    stages = {stage: {"state": state} for stage, state in zip(queue.STAGES, states)}
    assert queue.item_status(target, stages) == status


def test_concurrent_add_of_same_pdf(home, tmp_path):
    paper = tmp_path / "paper.pdf"
    paper.write_bytes(b"%PDF-concurrent")
    start = Barrier(2)

    def add(target):
        with closing(db.connect(paths.db_path(home))) as connection:
            start.wait(timeout=10)
            return queue.add(
                connection, home, str(paper), target=target, tier=1, note=None
            )

    with ThreadPoolExecutor(max_workers=2) as executor:
        results = list(executor.map(add, ("review", "audio")))
    assert sorted(created for _, created in results) == [False, True]
    with closing(db.connect(paths.db_path(home))) as connection:
        items, total = queue.list_items(connection, home)
    assert len(items) == total == 1
    assert items[0]["target"] == "audio"
    assert (home / items[0]["files"]["pdf"]).read_bytes() == paper.read_bytes()


def test_copy_failure_does_not_leave_queue_row(home, tmp_path, monkeypatch):
    paper = tmp_path / "paper.pdf"
    paper.write_bytes(b"%PDF-test")

    def fail_mid_copy(source, destination):
        destination.write_bytes(source.read_bytes()[:4])
        raise OSError("copy interrupted")

    monkeypatch.setattr(queue.shutil, "copyfile", fail_mid_copy)
    with closing(db.connect(paths.db_path(home))) as connection:
        with pytest.raises(OSError, match="copy interrupted"):
            queue.add(connection, home, str(paper), target="review", tier=1, note=None)
        assert queue.list_items(connection, home) == ([], 0)
    assert not any(file.is_file() for file in paths.library_dir(home).rglob("*"))


def test_move_when_float_positions_cannot_be_split(home):
    with closing(db.connect(paths.db_path(home))) as connection:
        first, second, third = [
            queue.add(connection, home, ref, target="review", tier=1, note=None)[0][
                "id"
            ]
            for ref in ("2611.00001", "2611.00002", "2611.00003")
        ]
        with connection:
            connection.execute(
                "UPDATE items SET position = ? WHERE id = ?",
                (math.nextafter(1, 2), second),
            )
        queue.move(connection, third, after=first)
        items, _ = queue.list_items(connection, home)
    assert [item["id"] for item in items] == [first, third, second]
    positions = [item["position"] for item in items]
    assert positions[0] < positions[1] < positions[2]
