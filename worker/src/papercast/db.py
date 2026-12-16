import json
import sqlite3
import time
from contextlib import closing, suppress
from pathlib import Path
from tempfile import TemporaryDirectory

SCHEMA_VERSION = 4

_LISTENING_SCHEMA = """
CREATE TABLE IF NOT EXISTS listening (
    item_id TEXT PRIMARY KEY REFERENCES items(id) ON DELETE CASCADE,
    state TEXT NOT NULL CHECK (state IN ('in_progress', 'finished')),
    position_s REAL NOT NULL CHECK (position_s >= 0),
    duration_s REAL,
    updated_at TEXT NOT NULL,
    device_id TEXT NOT NULL
)
"""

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
{_LISTENING_SCHEMA};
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


def _backup_before_migration(path: Path, version: int) -> None:
    backup = path.with_name(f"{path.name}.v{version}.bak")
    with suppress(OSError, sqlite3.Error):
        if backup.exists():
            return
        with TemporaryDirectory(dir=path.parent) as temporary:
            snapshot = Path(temporary) / backup.name
            # The separate reader can back up the committed WAL while migration holds the write lock.
            with (
                closing(sqlite3.connect(path)) as source,
                closing(sqlite3.connect(snapshot)) as destination,
            ):
                source.backup(destination)
            snapshot.replace(backup)


def _migrate_stage_states(connection: sqlite3.Connection) -> None:
    for row in connection.execute("SELECT id, stages FROM items").fetchall():
        stages = json.loads(row["stages"])
        changed = False
        for stage in stages.values():
            if stage["state"] == "waiting_quota":
                stage["state"] = "pending"
            elif stage["state"] == "needs_pdf":
                stage.update(state="failed", error="pdf_required")
            else:
                continue
            changed = True
        if changed:
            connection.execute(
                "UPDATE items SET stages = ? WHERE id = ?",
                (json.dumps(stages), row["id"]),
            )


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
        elif version in (1, 2, 3):
            with connection:
                connection.execute("BEGIN IMMEDIATE")
                # Another connection may have migrated while we waited for the lock.
                version = connection.execute("PRAGMA user_version").fetchone()[0]
                if version in (1, 2, 3):
                    _backup_before_migration(path, version)
                    if version == 1:
                        connection.execute("ALTER TABLE items ADD COLUMN authors TEXT")
                        connection.execute("ALTER TABLE items ADD COLUMN year INTEGER")
                        connection.execute("ALTER TABLE items ADD COLUMN venue TEXT")
                    if version < 3:
                        connection.execute(_LISTENING_SCHEMA)
                    _migrate_stage_states(connection)
                    connection.execute(f"PRAGMA user_version = {SCHEMA_VERSION}")
                elif version != SCHEMA_VERSION:
                    raise ValueError(f"Unsupported database schema version: {version}")
        elif version != SCHEMA_VERSION:
            raise ValueError(f"Unsupported database schema version: {version}")
    except BaseException:
        connection.close()
        raise
    return connection
