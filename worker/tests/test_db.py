import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
from threading import Barrier

import pytest

from papercast import db, queue
from papercast.db import SCHEMA_VERSION, connect
from papercast.paths import db_path


def test_initialize_and_reopen_database(home):
    path = db_path(home)
    with closing(connect(path)) as connection:
        assert connection.execute("PRAGMA journal_mode").fetchone()[0] == "wal"
        assert connection.execute("PRAGMA foreign_keys").fetchone()[0] == 1
        assert connection.execute("PRAGMA user_version").fetchone()[0] == SCHEMA_VERSION
        tables = connection.execute(
            "SELECT name FROM sqlite_master WHERE type = 'table'"
        )
        assert {row["name"] for row in tables} == {"items", "runs", "listening"}
        with connection:
            connection.execute(
                "INSERT INTO runs (run_id, started_at, trigger, mode) VALUES (?, ?, ?, ?)",
                ("run-1", "2026-12-06T09:00:00Z", "manual", "tick"),
            )

    with closing(connect(path)) as connection:
        assert (
            connection.execute("SELECT run_id FROM runs").fetchone()["run_id"]
            == "run-1"
        )
        assert connection.execute("PRAGMA foreign_keys").fetchone()[0] == 1


def test_refuse_unknown_schema_version(tmp_path):
    path = tmp_path / "future.db"
    with closing(sqlite3.connect(path)) as connection:
        connection.execute(f"PRAGMA user_version = {SCHEMA_VERSION + 1}")
    with pytest.raises(ValueError, match="Unsupported database schema version"):
        connect(path)


def create_legacy_database(connection, version):
    connection.executescript("""
        PRAGMA journal_mode = WAL;
        CREATE TABLE items (
            id TEXT PRIMARY KEY NOT NULL,
            title TEXT,
            source_kind TEXT NOT NULL,
            source_ref TEXT NOT NULL,
            target TEXT NOT NULL,
            tier INTEGER NOT NULL,
            position REAL NOT NULL,
            note TEXT,
            stages TEXT NOT NULL,
            attempts INTEGER NOT NULL DEFAULT 0,
            last_error TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE TABLE runs (
            run_id TEXT PRIMARY KEY NOT NULL,
            started_at TEXT NOT NULL,
            finished_at TEXT,
            trigger TEXT NOT NULL,
            mode TEXT NOT NULL,
            exit_code INTEGER,
            result_json TEXT
        );
        INSERT INTO items VALUES (
            'arxiv-2611.00001', 'Existing title', 'arxiv', '2611.00001',
            'review', 1, 1.0, NULL, '{}', 0, NULL, 'created', 'updated'
        );
        INSERT INTO runs (run_id, started_at, trigger, mode)
        VALUES ('run-1', 'started', 'manual', 'tick');
        PRAGMA user_version = 1;
    """)
    if version == 2:
        connection.executescript("""
            ALTER TABLE items ADD COLUMN authors TEXT;
            ALTER TABLE items ADD COLUMN year INTEGER;
            ALTER TABLE items ADD COLUMN venue TEXT;
            UPDATE items SET authors = '["Ada"]', year = 2026, venue = 'ICML';
            PRAGMA user_version = 2;
        """)


@pytest.mark.parametrize("version", [1, 2])
@pytest.mark.parametrize("workers", [1, 8])
def test_migrate_legacy_database(home, version, workers):
    home.mkdir()
    path = db_path(home)
    barrier = Barrier(workers)

    def migrate():
        barrier.wait(timeout=5)
        with closing(connect(path)) as connection:
            assert (
                connection.execute("PRAGMA user_version").fetchone()[0]
                == SCHEMA_VERSION
            )
            row = connection.execute(
                "SELECT title, authors, year, venue, updated_at FROM items"
            ).fetchone()
            metadata = (None, None, None) if version == 1 else ('["Ada"]', 2026, "ICML")
            assert tuple(row) == ("Existing title", *metadata, "updated")
            assert connection.execute("SELECT * FROM listening").fetchall() == []
            assert (
                connection.execute("SELECT run_id FROM runs").fetchone()[0] == "run-1"
            )

    # Keep the legacy connection open so the backup must include committed WAL data.
    with closing(sqlite3.connect(path)) as legacy:
        create_legacy_database(legacy, version)
        with ThreadPoolExecutor(max_workers=workers) as pool:
            connections = [pool.submit(migrate) for _ in range(workers)]
            for result in connections:
                result.result(timeout=10)

    backup = home / f"papercast.db.v{version}.bak"
    assert list(home.glob("*.bak")) == [backup]
    with closing(sqlite3.connect(backup)) as original:
        assert original.execute("PRAGMA user_version").fetchone()[0] == version
        assert (
            original.execute("SELECT title FROM items").fetchone()[0]
            == "Existing title"
        )
        assert original.execute("SELECT run_id FROM runs").fetchone()[0] == "run-1"
        assert (
            original.execute(
                "SELECT 1 FROM sqlite_master WHERE name = 'listening'"
            ).fetchone()
            is None
        )


def test_migration_keeps_existing_backup(home):
    home.mkdir()
    path = db_path(home)
    backup = home / "papercast.db.v2.bak"
    with closing(sqlite3.connect(path)) as legacy:
        create_legacy_database(legacy, 2)
        with closing(sqlite3.connect(backup)) as original:
            legacy.backup(original)
        with legacy:
            legacy.execute("UPDATE items SET title = 'Updated title'")
    with closing(connect(path)) as connection:
        assert (
            connection.execute("SELECT title FROM items").fetchone()[0]
            == "Updated title"
        )
    with closing(sqlite3.connect(backup)) as original:
        assert (
            original.execute("SELECT title FROM items").fetchone()[0]
            == "Existing title"
        )


def test_backup_failure_does_not_prevent_migration(home, monkeypatch):
    home.mkdir()
    path = db_path(home)
    with closing(sqlite3.connect(path)) as legacy:
        create_legacy_database(legacy, 2)

    def fail_backup(*args, **kwargs):
        raise OSError("Unable to create backup directory")

    monkeypatch.setattr(db, "TemporaryDirectory", fail_backup)
    with closing(connect(path)) as connection:
        assert connection.execute("PRAGMA user_version").fetchone()[0] == SCHEMA_VERSION
        assert (
            connection.execute("SELECT title FROM items").fetchone()[0]
            == "Existing title"
        )
    assert list(home.glob("*.bak")) == []


def test_concurrent_first_connections(home):
    path = db_path(home)
    barrier = Barrier(8)

    def initialize():
        barrier.wait(timeout=5)
        with closing(connect(path)) as connection:
            return connection.execute("PRAGMA user_version").fetchone()[0]

    with ThreadPoolExecutor(max_workers=8) as pool:
        connections = [pool.submit(initialize) for _ in range(8)]
        assert [result.result() for result in connections] == [SCHEMA_VERSION] * 8


def test_migrate_stage_states_from_version_three(home):
    path = db_path(home)
    with closing(connect(path)) as connection:
        deferred, _ = queue.add(
            connection, home, "2611.00001", target="review", tier=1, note=None
        )
        missing, _ = queue.add(
            connection, home, "2611.00002", target="review", tier=1, note=None
        )
        review = {
            "state": "waiting_quota",
            "attempts": 2,
            "error": "usage_low",
            "engine": "claude",
            "resets_at": "2026-12-17T12:00:00Z",
            "override": {"model": "custom"},
        }
        with connection:
            connection.execute("PRAGMA user_version = 3")
            connection.executemany(
                "UPDATE items SET stages = ? WHERE id = ?",
                [
                    (
                        json.dumps({"fetch": {"state": "done"}, "review": review}),
                        deferred["id"],
                    ),
                    (json.dumps({"fetch": {"state": "needs_pdf"}}), missing["id"]),
                ],
            )

    with closing(connect(path)) as connection:
        items, _ = queue.list_items(connection, home)
        assert items[0]["status"] == "in_progress"
        assert items[0]["stages"]["review"] == {**review, "state": "pending"}
        assert items[1]["status"] == "failed"
        assert items[1]["stages"]["fetch"] == {
            "state": "failed",
            "error": "pdf_required",
        }
