from collections.abc import Callable
from dataclasses import dataclass
from datetime import UTC, datetime
from typing import Literal

from ..config import EngineConfig, EngineLimits
from .usage import Usage, min_remaining


@dataclass(frozen=True)
class Choice:
    engine: str
    model: str
    fallback_used: bool
    warnings: tuple[str, ...]


@dataclass(frozen=True)
class Unavailable:
    engine: str
    reason: Literal["usage_low", "limit_reached", "not_installed"]
    remaining_pct: float | None
    threshold_pct: int | None
    resets_at: str | None


def choose(
    stage: EngineConfig,
    limits: EngineLimits,
    *,
    installed: Callable[[str], bool],
    read_usage: Callable[[str], Usage | None],
    fallback_models: dict[str, str] | None = None,
) -> Choice | Unavailable:
    def check(engine: str, model: str, fallback_used: bool) -> Choice | Unavailable:
        if engine == "fake":
            return Choice(engine, model, fallback_used, ())
        threshold = getattr(limits, f"{engine}_min_remaining_pct", None)
        if threshold is None or not installed(engine):
            return Unavailable(engine, "not_installed", None, threshold, None)
        usage = read_usage(engine)
        if usage is None:
            return Choice(engine, model, fallback_used, ("usage_unknown",))

        low_windows = [
            window for window in usage.windows if window.remaining_pct < threshold
        ]
        if not low_windows and not usage.limit_reached:
            return Choice(engine, model, fallback_used, ())

        # A provider-wide limit may not identify a window. Use the latest known reset.
        resets = [
            window.resets_at
            for window in (low_windows or usage.windows)
            if window.resets_at is not None
        ]
        return Unavailable(
            engine,
            "limit_reached" if usage.limit_reached else "usage_low",
            min_remaining(usage).remaining_pct if usage.windows else None,
            threshold,
            max(resets, key=_reset_time, default=None),
        )

    primary = check(stage.engine, stage.model, False)
    if isinstance(primary, Unavailable) and stage.fallback:
        fallback = check(
            stage.fallback, (fallback_models or {}).get(stage.fallback, ""), True
        )
        if isinstance(fallback, Choice):
            return fallback
    return primary


def _reset_time(value: str) -> datetime:
    parsed = datetime.fromisoformat(value)
    return parsed if parsed.tzinfo is not None else parsed.replace(tzinfo=UTC)
