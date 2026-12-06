from .base import Engine
from .claude import ClaudeEngine
from .codex import CodexEngine
from .fake import FakeEngine

_ENGINES = {"claude": ClaudeEngine, "codex": CodexEngine, "fake": FakeEngine}


def get(name: str) -> Engine:
    try:
        factory = _ENGINES[name]
    except KeyError:
        raise ValueError(f"Unknown engine: {name!r}") from None
    return factory()
