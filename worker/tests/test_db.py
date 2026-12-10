import sqlite3
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
from threading import Barrier

import pytest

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
        assert {row["name"] for row in tables} == {"items", "runs"}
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


@pytest.mark.parametrize("workers", [1, 8])
def test_migrate_schema_version_one(tmp_path, workers):
    path = tmp_path / "legacy.db"
    with closing(sqlite3.connect(path)) as connection:
        connection.executescript("""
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
            INSERT INTO items VALUES (
                'arxiv-2611.00001', 'Existing title', 'arxiv', '2611.00001',
                'review', 1, 1.0, NULL, '{}', 0, NULL, 'created', 'updated'
            );
            PRAGMA user_version = 1;
        """)

    barrier = Barrier(workers)

    def migrate():
        barrier.wait(timeout=5)
        with closing(connect(path)) as connection:
            assert connection.execute("PRAGMA user_version").fetchone()[0] == 2
            row = connection.execute(
                "SELECT title, authors, year, venue, updated_at FROM items"
            ).fetchone()
            assert tuple(row) == ("Existing title", None, None, None, "updated")

    with ThreadPoolExecutor(max_workers=workers) as pool:
        connections = [pool.submit(migrate) for _ in range(workers)]
        for result in connections:
            result.result()
    with closing(connect(path)) as connection:
        assert connection.execute("PRAGMA user_version").fetchone()[0] == 2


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
