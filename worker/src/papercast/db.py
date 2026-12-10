import sqlite3
import time
from pathlib import Path

SCHEMA_VERSION = 2

_SCHEMA = f"""
BEGIN IMMEDIATE;
CREATE TABLE IF NOT EXISTS items (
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
    updated_at TEXT NOT NULL,
    authors TEXT,
    year INTEGER,
    venue TEXT
);
CREATE TABLE IF NOT EXISTS runs (
    run_id TEXT PRIMARY KEY NOT NULL,
    started_at TEXT NOT NULL,
    finished_at TEXT,
    trigger TEXT NOT NULL,
    mode TEXT NOT NULL,
    exit_code INTEGER,
    result_json TEXT
);
PRAGMA user_version = {SCHEMA_VERSION};
COMMIT;
"""


def _enable_wal(connection: sqlite3.Connection) -> None:
    # A WAL mode change can return SQLITE_BUSY without using SQLite's busy timeout.
    deadline = time.monotonic() + 5
    while True:
        try:
            mode = connection.execute("PRAGMA journal_mode = WAL").fetchone()[0]
        except sqlite3.OperationalError as error:
            if (
                error.sqlite_errorcode != sqlite3.SQLITE_BUSY
                or time.monotonic() >= deadline
            ):
                raise
            time.sleep(0.02)
            continue
        if mode != "wal":
            raise sqlite3.OperationalError("Could not enable WAL mode")
        return


def connect(path: Path) -> sqlite3.Connection:
    path.parent.mkdir(parents=True, exist_ok=True)
    connection = sqlite3.connect(path)
    try:
        connection.row_factory = sqlite3.Row
        _enable_wal(connection)
        connection.execute("PRAGMA foreign_keys = ON")
        version = connection.execute("PRAGMA user_version").fetchone()[0]
        if version == 0:
            connection.executescript(_SCHEMA)
        elif version == 1:
            with connection:
                connection.execute("BEGIN IMMEDIATE")
                # Another connection may have migrated while we waited for the lock.
                if connection.execute("PRAGMA user_version").fetchone()[0] == 1:
                    connection.execute("ALTER TABLE items ADD COLUMN authors TEXT")
                    connection.execute("ALTER TABLE items ADD COLUMN year INTEGER")
                    connection.execute("ALTER TABLE items ADD COLUMN venue TEXT")
                    connection.execute("PRAGMA user_version = 2")
        elif version != SCHEMA_VERSION:
            raise ValueError(f"Unsupported database schema version: {version}")
    except BaseException:
        connection.close()
        raise
    return connection
