import json
import re
import shutil
from collections.abc import Iterable
from datetime import UTC, datetime
from hashlib import sha256
from math import isfinite
from pathlib import Path
from sqlite3 import Connection, Row
from tempfile import TemporaryDirectory

from papercast import lock, paths, resolver
from papercast.stages import audio

STAGES = ("fetch", "review", "script", "audio")
TARGETS = STAGES[1:]
STATUSES = ("queued", "in_progress", "ready", "blocked", "failed")
BLOCKED_STATES = ("waiting_quota", "needs_pdf")
RETRY_STATES = ("failed", *BLOCKED_STATES)
LISTENING_STATES = ("in_progress", "finished")
_ITEM_SELECT = """
SELECT items.*, listening.state AS listening_state, listening.position_s,
       listening.duration_s, listening.updated_at AS listening_updated_at
FROM items LEFT JOIN listening ON listening.item_id = items.id
"""
_FILES = {
    "pdf": ("paper.pdf",),
    "review": ("review.md",),
    "script": ("script.json", "script.md"),
    "audio": ("episode.m4a",),
    "timings": ("timings.json",),
}


class ItemNotFound(Exception):
    def __init__(self, item_id: str):
        super().__init__(f"item {item_id} does not exist")


def _now() -> str:
    return datetime.now(UTC).isoformat().replace("+00:00", "Z")


def _stages(row: Row) -> dict:
    stages = json.loads(row["stages"])
    return {stage: stages.get(stage, {"state": "pending"}) for stage in STAGES}


def item_status(target: str, stages: dict) -> str:
    states = [
        stages.get(stage, {}).get("state", "pending")
        for stage in STAGES[: STAGES.index(target) + 1]
    ]
    if "running" in states:
        return "in_progress"
    if "failed" in states:
        return "failed"
    if any(state in BLOCKED_STATES for state in states):
        return "blocked"
    if all(state == "done" for state in states):
        return "ready"
    return "queued" if all(state == "pending" for state in states) else "in_progress"


def status_counts(connection: Connection) -> dict[str, int]:
    counts = dict.fromkeys(STATUSES, 0)
    for row in connection.execute("SELECT target, stages FROM items"):
        counts[item_status(row["target"], json.loads(row["stages"]))] += 1
    return counts


def get_row(connection: Connection, item_id: str) -> Row:
    row = connection.execute(
        _ITEM_SELECT + " WHERE items.id = ?", (item_id,)
    ).fetchone()
    if row is None:
        raise ItemNotFound(item_id)
    return row


def _sync_summary(directory: Path) -> dict | None:
    # Match sync.read_state without importing sync, which depends on queue.
    try:
        state = json.loads((directory / "sync.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    if (
        not isinstance(state, dict)
        or state.get("v") != 1
        or not isinstance(state.get("artifacts"), dict)
        or not isinstance(state.get("attempts"), int)
        or state.get("state") not in ("uploaded", "pending", "failed")
    ):
        return None
    return {key: state.get(key) for key in ("state", "error", "uploaded_at")}


def item_json(root: Path, row: Row) -> dict:
    directory = paths.library_dir(root) / row["id"]
    files = {}
    for kind, filenames in _FILES.items():
        files[kind] = next(
            (
                str(file.relative_to(root))
                for name in filenames
                if (file := directory / name).is_file()
            ),
            None,
        )
    stages = _stages(row)
    listening = None
    if row["listening_state"] is not None:
        listening = {
            "state": row["listening_state"],
            "position_s": row["position_s"],
            "duration_s": row["duration_s"],
            "updated_at": row["listening_updated_at"],
        }
    return {
        "id": row["id"],
        "title": row["title"],
        "authors": json.loads(row["authors"]) if row["authors"] is not None else [],
        "year": row["year"],
        "venue": row["venue"],
        "source": {"kind": row["source_kind"], "ref": row["source_ref"]},
        "target": row["target"],
        "status": item_status(row["target"], stages),
        "stages": stages,
        "position": row["position"],
        "tier": row["tier"],
        "note": row["note"],
        "files": files,
        "listening": listening,
        "sync": _sync_summary(directory),
        "created_at": row["created_at"],
        "updated_at": row["updated_at"],
    }


def list_items(
    connection: Connection,
    root: Path,
    *,
    status: str | None = None,
    target: str | None = None,
    limit: int | None = None,
) -> tuple[list[dict], int]:
    rows = [
        row
        for row in connection.execute(_ITEM_SELECT + " ORDER BY tier, position, id")
        if (target is None or row["target"] == target)
        and (status is None or item_status(row["target"], _stages(row)) == status)
    ]
    return [item_json(root, row) for row in rows[:limit]], len(rows)


def _writable_item_dir(root: Path, item_id: str) -> Path:
    library = paths.library_dir(root)
    directory = library / item_id
    relative = directory.relative_to(library)
    if (
        not relative.parts
        or ".." in relative.parts
        or directory.resolve() != root.resolve() / library.name / relative
    ):
        raise ValueError("Invalid library item directory")
    return directory


def _copy_pdf(root: Path, item_id: str, source: Path) -> None:
    directory = _writable_item_dir(root, item_id)
    directory.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=directory) as temporary:
        temp_path = Path(temporary) / "paper.pdf"
        shutil.copyfile(source, temp_path)
        temp_path.replace(directory / "paper.pdf")


def add(
    connection: Connection,
    root: Path,
    ref: str,
    *,
    target: str,
    tier: int,
    note: str | None,
) -> tuple[dict, bool]:
    kind, source_ref, item_id = resolver.resolve(ref)
    stages = {stage: {"state": "pending"} for stage in STAGES}
    title = None
    if kind == "pdf":
        stages["fetch"]["state"] = "done"
        title = " ".join(Path(source_ref).stem.split()) or None
    now = _now()
    with connection:
        cursor = connection.execute(
            """
            INSERT INTO items (
                id, source_kind, source_ref, target, tier, position,
                note, stages, title, created_at, updated_at
            ) VALUES (
                ?, ?, ?, ?, ?,
                (SELECT COALESCE(MAX(position), 0) + 1 FROM items WHERE tier = ?),
                ?, ?, ?, ?, ?
            ) ON CONFLICT(id) DO NOTHING
            """,
            (
                item_id,
                kind,
                source_ref,
                target,
                tier,
                tier,
                note,
                json.dumps(stages),
                title,
                now,
                now,
            ),
        )
        created = cursor.rowcount == 1
        row = get_row(connection, item_id)
        if created and kind == "pdf":
            _copy_pdf(root, item_id, Path(source_ref))
        if TARGETS.index(target) > TARGETS.index(row["target"]):
            row = _set_target(connection, row, target)
        return item_json(root, row), created


def add_import(
    connection: Connection,
    root: Path,
    *,
    title: str,
    audio_path: Path | None = None,
    review_path: Path | None = None,
    pdf_path: Path | None = None,
    authors: list[str] | None = None,
    year: int | None = None,
    venue: str | None = None,
    target: str = "review",
) -> tuple[dict, bool, list[str]]:
    from papercast import fetcher  # fetcher also uses the queue helpers.

    if audio_path is None and review_path is None:
        raise ValueError("Provide at least one of --audio or --review")
    title, authors_json = _normalize_metadata(title, authors, year)
    stages = {stage: {"state": "pending"} for stage in STAGES}
    imported = {"state": "done", "imported": True}
    skipped = {**imported, "skipped": True}
    stages["fetch"] = imported
    if audio_path is not None:
        target = "audio"
        stages.update(review=skipped, script=skipped, audio=imported)
    if review_path is not None:
        stages["review"] = imported

    inputs = (
        ("audio", audio_path, (".m4a", ".mp3", ".wav"), "episode.m4a"),
        ("review", review_path, (".md", ".txt"), "review.md"),
        ("pdf", pdf_path, (".pdf",), "paper.pdf"),
    )
    digest = sha256(title.encode())
    warnings = []
    imported_parts = []
    audio_to_convert = None
    root.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix=".import-", dir=root) as temporary:
        staging_root = Path(temporary)
        staging = paths.library_dir(staging_root) / "item"
        staging.mkdir(parents=True)
        for part, source, extensions, filename in inputs:
            if source is None:
                continue
            source = source.expanduser()
            suffix = source.suffix.lower()
            if suffix not in extensions:
                raise ValueError(f"--{part} expects {', '.join(extensions)}")
            if not source.is_file():
                raise ValueError(f"File not found for --{part}: {source}")
            destination = staging / filename
            if part == "audio" and suffix != ".m4a":
                destination = audio_to_convert = staging / f"input{suffix}"
            with source.open("rb") as original, destination.open("wb") as copy:
                while chunk := original.read(1024 * 1024):
                    digest.update(chunk)
                    copy.write(chunk)
            imported_parts.append(part)

        item_id = f"import-{digest.hexdigest()[:12]}"
        try:
            existing = get_row(connection, item_id)
        except ItemNotFound:
            pass
        else:
            return item_json(root, existing), False, warnings

        if audio_to_convert is not None:
            audio._convert(audio_to_convert, staging / "episode.m4a")
            audio_to_convert.unlink()
        if pdf_path is not None:
            result = fetcher.extract_text(staging.name, staging_root)
            if result.state != "done":
                warnings.append(f"PDF text extraction failed: {result.error}")
        (staging / "meta.json").write_text(
            json.dumps({"imported_parts": imported_parts}) + "\n", encoding="utf-8"
        )

        now = _now()
        with connection:
            cursor = connection.execute(
                """
                INSERT INTO items (
                    id, source_kind, source_ref, title, authors, year, venue,
                    target, tier, position, stages, created_at, updated_at
                ) VALUES (
                    ?, 'import', ?, ?, ?, ?, NULLIF(?, ''), ?, 1,
                    (SELECT COALESCE(MAX(position), 0) + 1 FROM items WHERE tier = 1),
                    ?, ?, ?
                ) ON CONFLICT(id) DO NOTHING
                """,
                (
                    item_id,
                    title,
                    title,
                    authors_json,
                    year,
                    venue,
                    target,
                    json.dumps(stages),
                    now,
                    now,
                ),
            )
            created = cursor.rowcount == 1
            if created:
                directory = _writable_item_dir(root, item_id)
                directory.parent.mkdir(parents=True, exist_ok=True)
                if directory.is_dir():
                    # A queue removal can leave files that the user chose to keep.
                    for file in staging.iterdir():
                        file.replace(directory / file.name)
                else:
                    staging.replace(directory)
            return item_json(root, get_row(connection, item_id)), created, warnings


def move(
    connection: Connection,
    item_id: str,
    *,
    top: bool = False,
    after: str | None = None,
    tier: int | None = None,
) -> Row:
    with connection:
        connection.execute("BEGIN IMMEDIATE")
        row = get_row(connection, item_id)
        if after == item_id:
            return row
        if after is not None:
            tier = get_row(connection, after)["tier"]
        elif top:
            tier = connection.execute("SELECT MIN(tier) FROM items").fetchone()[0]

        peers = connection.execute(
            "SELECT id, position FROM items WHERE tier = ? AND id != ? ORDER BY position, id",
            (tier, item_id),
        ).fetchall()
        index = len(peers)
        if top:
            index = 0
        elif after is not None:
            index = next(i + 1 for i, peer in enumerate(peers) if peer["id"] == after)

        before = peers[index - 1]["position"] if index else None
        following = peers[index]["position"] if index < len(peers) else None
        if before is None:
            position = following - 1 if following is not None else 1.0
        elif following is None:
            position = before + 1
        else:
            position = before / 2 + following / 2

        if (before is not None and position <= before) or (
            following is not None and position >= following
        ):
            # Re-space the tier when repeated moves exhaust the float gap.
            connection.executemany(
                "UPDATE items SET position = ? WHERE id = ?",
                ((2 * i, peer["id"]) for i, peer in enumerate(peers, start=1)),
            )
            position = 2 * index + 1

        connection.execute(
            "UPDATE items SET tier = ?, position = ?, updated_at = ? WHERE id = ?",
            (tier, position, _now(), item_id),
        )
        return get_row(connection, item_id)


def _set_target(connection: Connection, row: Row, target: str) -> Row:
    if target == row["target"]:
        return row
    stages = _stages(row)
    for stage in STAGES[STAGES.index(row["target"]) + 1 : STAGES.index(target) + 1]:
        if stages[stage]["state"] in RETRY_STATES:
            stages[stage] = _retry_record(stages[stage])
    connection.execute(
        "UPDATE items SET target = ?, stages = ?, updated_at = ? WHERE id = ?",
        (target, json.dumps(stages), _now(), row["id"]),
    )
    return get_row(connection, row["id"])


def set_target(connection: Connection, item_id: str, target: str) -> Row:
    with connection:
        connection.execute("BEGIN IMMEDIATE")
        return _set_target(connection, get_row(connection, item_id), target)


def _normalize_metadata(
    title: str | None, authors: list[str] | None, year: int | None
) -> tuple[str | None, str | None]:
    if title is not None:
        title = title.strip()
        if not title:
            raise ValueError("Title must not be blank")
    if year is not None and (not isinstance(year, int) or not 1000 <= year <= 2999):
        raise ValueError("Year must be an integer between 1000 and 2999")
    authors_json = None
    if authors is not None:
        authors_json = json.dumps(
            [name for author in authors if (name := author.strip())]
        )
    return title, authors_json


def edit(
    connection: Connection,
    item_id: str,
    *,
    title: str | None = None,
    authors: list[str] | None = None,
    year: int | None = None,
    venue: str | None = None,
) -> Row:
    title, authors_json = _normalize_metadata(title, authors, year)
    with connection:
        connection.execute("BEGIN IMMEDIATE")
        connection.execute(
            """
            UPDATE items SET title = COALESCE(:title, title),
                authors = COALESCE(:authors, authors), year = COALESCE(:year, year),
                venue = CASE WHEN :venue IS NULL THEN venue ELSE NULLIF(:venue, '') END,
                updated_at = :updated_at
            WHERE id = :id
            """,
            {
                "title": title,
                "authors": authors_json,
                "year": year,
                "venue": venue,
                "updated_at": _now(),
                "id": item_id,
            },
        )
        return get_row(connection, item_id)


def set_listening(
    connection: Connection,
    home: Path,
    item_id: str,
    *,
    position_s: float,
    state: str,
    duration_s: float | None = None,
    updated_at: str | None = None,
) -> dict:
    if state not in LISTENING_STATES:
        raise ValueError("State must be in_progress or finished")
    if not isfinite(position_s) or position_s < 0:
        raise ValueError("Position must be a finite nonnegative number of seconds")
    if duration_s is not None:
        if not isfinite(duration_s) or duration_s <= 0:
            raise ValueError("Duration must be a finite positive number of seconds")
        position_s = min(position_s, duration_s)

    try:
        timestamp = datetime.fromisoformat(_now() if updated_at is None else updated_at)
        if timestamp.tzinfo is None:
            raise ValueError("Missing timezone")
        updated_at = timestamp.astimezone(UTC).isoformat().replace("+00:00", "Z")
    except (ValueError, OverflowError) as error:
        raise ValueError(
            "Updated at must be an ISO 8601 timestamp with a timezone"
        ) from error

    with connection:
        connection.execute("BEGIN IMMEDIATE")
        get_row(connection, item_id)
        stored = connection.execute(
            "SELECT * FROM listening WHERE item_id = ?", (item_id,)
        ).fetchone()
        if (
            stored is not None
            and datetime.fromisoformat(stored["updated_at"]) > timestamp
        ):
            return {**stored, "applied": False}

        row = connection.execute(
            """
            INSERT INTO listening (item_id, state, position_s, duration_s, updated_at, device_id)
            VALUES (?, ?, ?, ?, ?, ?)
            ON CONFLICT(item_id) DO UPDATE SET state = excluded.state,
                position_s = excluded.position_s, duration_s = excluded.duration_s,
                updated_at = excluded.updated_at, device_id = excluded.device_id
            RETURNING *
            """,
            (item_id, state, position_s, duration_s, updated_at, paths.device_id(home)),
        ).fetchone()
        return {**row, "applied": True}


def clear_listening(connection: Connection, item_id: str) -> bool:
    with connection:
        connection.execute("BEGIN IMMEDIATE")
        get_row(connection, item_id)
        deleted = connection.execute(
            "DELETE FROM listening WHERE item_id = ?", (item_id,)
        )
        return deleted.rowcount == 1


def set_metadata(
    connection: Connection,
    item_id: str,
    *,
    authors: Iterable[str] | None,
    year: int | None,
    venue: str | None,
) -> bool:
    """Fill only empty (NULL) metadata so values the user edited are kept."""
    if authors is None and year is None and venue is None:
        return False
    with connection:
        connection.execute("BEGIN IMMEDIATE")
        changed = connection.execute(
            """
            UPDATE items SET authors = COALESCE(authors, :authors),
                year = COALESCE(year, :year), venue = COALESCE(venue, :venue),
                updated_at = :updated_at
            WHERE id = :id AND (
                (authors IS NULL AND :authors IS NOT NULL)
                OR (year IS NULL AND :year IS NOT NULL)
                OR (venue IS NULL AND :venue IS NOT NULL))
            """,
            {
                "authors": None if authors is None else json.dumps(list(authors)),
                "year": year,
                "venue": venue,
                "updated_at": _now(),
                "id": item_id,
            },
        ).rowcount
    return changed > 0


def set_fetch_result(
    connection: Connection,
    item_id: str,
    *,
    state: str,
    title: str | None,
    error: str | None,
) -> None:
    with connection:
        connection.execute("BEGIN IMMEDIATE")
        stages = _stages(get_row(connection, item_id))
        previous = stages["fetch"]
        stage = {"state": state}
        if state == "failed":
            stage["attempts"] = previous.get("attempts", 0) + 1
        elif "attempts" in previous:
            stage["attempts"] = previous["attempts"]
        if error is not None:
            stage["error"] = error
        stages["fetch"] = stage
        connection.execute(
            "UPDATE items SET stages = ?, title = COALESCE(?, title), updated_at = ? WHERE id = ?",
            (json.dumps(stages), title if state == "done" else None, _now(), item_id),
        )


def set_stage_result(
    connection: Connection,
    item_id: str,
    stage: str,
    *,
    state: str,
    error: str | None = None,
    resets_at: str | None = None,
    engine: str | None = None,
    model: str | None = None,
    model_used: str | None = None,
    fallback_used: bool | None = None,
    models: dict | None = None,
    require_prerequisites: bool = False,
) -> bool:
    with connection:
        connection.execute("BEGIN IMMEDIATE")
        stages = _stages(get_row(connection, item_id))
        if require_prerequisites and any(
            stages[name]["state"] != "done" for name in STAGES[: STAGES.index(stage)]
        ):
            return False
        previous = stages[stage]
        result = {"state": state}
        if state == "failed":
            result["attempts"] = previous.get("attempts", 0) + 1
        elif "attempts" in previous:
            result["attempts"] = previous["attempts"]
        for key, value in (
            ("error", error),
            ("resets_at", resets_at),
            ("engine", engine),
            ("model", model or None),
            ("model_used", model_used or None),
            ("fallback_used", fallback_used),
            ("models", models),
            ("override", previous.get("override")),
        ):
            if value is not None:
                result[key] = value
        stages[stage] = result
        connection.execute(
            "UPDATE items SET stages = ?, updated_at = ? WHERE id = ?",
            (json.dumps(stages), _now(), item_id),
        )

    return True


def reset_running(connection: Connection) -> int:
    count = 0
    with connection:
        connection.execute("BEGIN IMMEDIATE")
        for row in connection.execute("SELECT id, stages FROM items").fetchall():
            stages = _stages(row)
            changed = False
            for name, previous in stages.items():
                if previous["state"] == "running":
                    stages[name] = {"state": "pending"}
                    for key in ("attempts", "override"):
                        if key in previous:
                            stages[name][key] = previous[key]
                    count += 1
                    changed = True
            if changed:
                connection.execute(
                    "UPDATE items SET stages = ?, updated_at = ? WHERE id = ?",
                    (json.dumps(stages), _now(), row["id"]),
                )
    return count


def _retry_record(previous: dict) -> dict:
    record = {"state": "pending", "attempts": 0}
    if "override" in previous:
        record["override"] = previous["override"]
    return record


def retry(connection: Connection, item_id: str, stage: str | None) -> Row:
    with connection:
        connection.execute("BEGIN IMMEDIATE")
        row = get_row(connection, item_id)
        stages = _stages(row)
        for name in (stage,) if stage is not None else STAGES:
            previous = stages[name]
            if previous["state"] in RETRY_STATES:
                stages[name] = _retry_record(previous)
                connection.execute(
                    "UPDATE items SET stages = ?, updated_at = ? WHERE id = ?",
                    (json.dumps(stages), _now(), item_id),
                )
                return get_row(connection, item_id)
        return row


def remake(
    connection: Connection,
    item_id: str,
    from_stage: str,
    overrides: dict[str, dict[str, str | None]],
) -> Row:
    if from_stage not in STAGES[1:]:
        raise ValueError("Remake must start at review, script, or audio")
    start = STAGES.index(from_stage)
    affected = STAGES[start:]
    with connection:
        connection.execute("BEGIN IMMEDIATE")
        row = get_row(connection, item_id)
        stages = _stages(row)
        if any(record["state"] == "running" for record in stages.values()):
            raise lock.Busy("Another worker is running")
        if any(stages[name].get("imported") is True for name in affected):
            raise ValueError("imported stage cannot be remade")
        for name in affected:
            stages[name] = {"state": "pending", "attempts": 0}
            if name in overrides:
                stages[name]["override"] = overrides[name]
        target = STAGES[max(start, STAGES.index(row["target"]))]
        connection.execute(
            "UPDATE items SET target = ?, stages = ?, updated_at = ? WHERE id = ?",
            (target, json.dumps(stages), _now(), item_id),
        )
        return get_row(connection, item_id)


def remake_as_new(
    connection: Connection,
    root: Path,
    item_id: str,
    from_stage: str,
    overrides: dict[str, dict[str, str | None]],
) -> Row:
    if from_stage not in ("review", "script"):
        raise ValueError("Remake as new must start at review or script")
    start = STAGES.index(from_stage)
    directory = None
    try:
        with connection:
            connection.execute("BEGIN IMMEDIATE")
            row = get_row(connection, item_id)
            stages = _stages(row)
            for name in STAGES[:start]:
                if stages[name]["state"] != "done":
                    raise ValueError(
                        f"{name} must be done before remaking {from_stage}"
                    )
                stages[name].pop("override", None)
                stages[name].pop("attempts", None)
            for name in STAGES[start:]:
                if stages[name].get("imported") is True:
                    raise ValueError("imported stage cannot be remade")
                stages[name] = {"state": "pending", "attempts": 0}
                if name in overrides:
                    stages[name]["override"] = overrides[name]

            source = _writable_item_dir(root, item_id)
            if not (source / "paper.txt").is_file():
                raise ValueError("paper text missing")
            filenames = ["paper.txt"]
            if (source / "paper.pdf").exists() or (source / "paper.pdf").is_symlink():
                filenames.append("paper.pdf")
            if from_stage == "script":
                if not (source / "review.md").is_file():
                    raise ValueError("review missing")
                filenames.append("review.md")

            base_id = re.sub(r"-v[0-9]+$", "", item_id)
            version = 2
            while True:
                new_id = f"{base_id}-v{version}"
                candidate = paths.library_dir(root) / new_id
                occupied = connection.execute(
                    "SELECT 1 FROM items WHERE id = ?", (new_id,)
                ).fetchone()
                if (
                    occupied is None
                    and not candidate.exists()
                    and not candidate.is_symlink()
                ):
                    candidate = _writable_item_dir(root, new_id)
                    candidate.mkdir(parents=True)
                    directory = candidate
                    break
                version += 1

            target = STAGES[max(start, STAGES.index(row["target"]))]
            now = _now()
            connection.execute(
                """
                INSERT INTO items (
                    id, title, authors, year, venue, source_kind, source_ref, note,
                    tier, target, position, stages, created_at, updated_at
                )
                SELECT ?, title, authors, year, venue, source_kind, source_ref, note,
                       tier, ?,
                       (SELECT COALESCE(MAX(position), 0) + 1 FROM items WHERE tier = original.tier),
                       ?, ?, ?
                FROM items AS original WHERE id = ?
                """,
                (new_id, target, json.dumps(stages), now, now, item_id),
            )
            with TemporaryDirectory(dir=directory) as temporary:
                for name in filenames:
                    temp_path = Path(temporary) / name
                    shutil.copyfile(source / name, temp_path)
                    temp_path.replace(directory / name)
            return get_row(connection, new_id)
    except BaseException:
        if directory is not None:
            shutil.rmtree(directory)
        raise


def remove(
    connection: Connection, root: Path, item_id: str, *, delete_files: bool
) -> bool:
    get_row(connection, item_id)
    # shortcut: The lock is worker-wide, narrow removal once runs track the active item in pc-dc9.7.
    with lock.acquire(paths.lock_path(root), {}), connection:
        connection.execute("BEGIN IMMEDIATE")
        get_row(connection, item_id)
        deleted = False
        if delete_files:
            directory = _writable_item_dir(root, item_id)
            if directory.exists():
                shutil.rmtree(directory)
                deleted = True
        connection.execute("DELETE FROM items WHERE id = ?", (item_id,))
        return deleted
