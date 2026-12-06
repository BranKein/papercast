"""One JSONL run log at <home>/logs/papercast.jsonl.

Holds every run event plus engine attempts and failures. Never prompts or paper text.
"""

import json
import os
from datetime import UTC, datetime
from pathlib import Path
from typing import TextIO

from papercast import paths

NAME = "papercast.jsonl"
MAX_BYTES = (
    10 * 1024 * 1024
)  # shortcut: keeps one old file (.1), switch to dated files if more history is needed.

_stream: TextIO | None = None
_run_id: str | None = None


def configure(home: Path, run_id: str) -> None:
    global _stream, _run_id
    close()
    try:
        path = paths.logs_dir(home) / NAME
        path.parent.mkdir(parents=True, exist_ok=True)
        if path.exists() and path.stat().st_size > MAX_BYTES:
            os.replace(path, path.with_name(NAME + ".1"))
        _stream = open(path, "a", encoding="utf-8", opener=_private)  # noqa: SIM115 -- held open until close()
        _run_id = run_id
    except OSError:
        _stream = None  # Logging must never stop a run.


def _private(path, flags):
    return os.open(path, flags, 0o600)


def close() -> None:
    global _stream, _run_id
    if _stream is not None:
        _stream.close()
    _stream = _run_id = None


def write(event: str, **fields) -> None:
    if _stream is None:
        return
    payload = {
        "ts": datetime.now(UTC).isoformat().replace("+00:00", "Z"),
        "run_id": _run_id,
        "event": event,
        **fields,
    }
    try:
        _stream.write(json.dumps(payload, ensure_ascii=False, default=str) + "\n")
        _stream.flush()
    except (OSError, ValueError):
        pass
