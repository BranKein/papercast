import json
import os
from pathlib import Path

from .base import Engine
from .claude import ClaudeEngine
from .codex import CodexEngine
from .fake import FakeEngine


def _fake() -> FakeEngine:
    # Subprocess E2E tests cannot inject an engine, so they point these at test data.
    answers = os.environ.get("PAPERCAST_FAKE_ANSWERS")
    return FakeEngine(
        json.loads(Path(answers).read_text(encoding="utf-8")) if answers else None,
        wait_s=float(os.environ.get("PAPERCAST_FAKE_WAIT_S", "0")),
    )


_ENGINES = {"claude": ClaudeEngine, "codex": CodexEngine, "fake": _fake}


def get(name: str) -> Engine:
    try:
        factory = _ENGINES[name]
    except KeyError:
        raise ValueError(f"Unknown engine: {name!r}") from None
    return factory()
