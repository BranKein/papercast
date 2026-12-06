import tomllib
from dataclasses import dataclass, field, fields, is_dataclass, replace
from pathlib import Path


@dataclass(frozen=True)
class EngineConfig:
    engine: str
    fallback: str
    model: str = ""


@dataclass(frozen=True)
class EngineLimits:
    claude_min_remaining_pct: int = 15
    codex_min_remaining_pct: int = 15


@dataclass(frozen=True)
class AudioConfig:
    backend: str = "qwen3"


def _default_engines() -> dict[str, EngineConfig]:
    writer = EngineConfig("codex", "claude")
    return {
        "review": EngineConfig("claude", "codex"),
        "script_writer": writer,
        "script_expander": writer,
        "script_editor": writer,
    }


@dataclass(frozen=True)
class Config:
    default_target: str = "review"
    items_per_tick: int = 1
    tick_interval_hours: int = 6
    engines: dict[str, EngineConfig] = field(default_factory=_default_engines)
    engine_limits: EngineLimits = field(default_factory=EngineLimits)
    audio: AudioConfig = field(default_factory=AudioConfig)


def _read_settings(defaults, values, warnings, prefix=""):
    if not isinstance(values, dict):
        raise TypeError(f"Expected a table for {prefix.rstrip('.')}")
    known = {item.name for item in fields(defaults)}
    overrides = {}
    for key, value in values.items():
        name = f"{prefix}{key}"
        if key not in known:
            warnings.append(f"Unknown config key: {name!r}")
            continue
        default = getattr(defaults, key)
        if is_dataclass(default):
            value = _read_settings(default, value, warnings, f"{name}.")
        elif type(value) is not type(default):
            raise TypeError(f"Invalid type for config key {name!r}")
        overrides[key] = value
    return replace(defaults, **overrides)


def load(path: Path) -> tuple[Config, list[str]]:
    try:
        with path.open("rb") as stream:
            values = tomllib.load(stream)
    except FileNotFoundError:
        return Config(), []

    warnings = []
    engine_values = values.pop("engines", {})
    if not isinstance(engine_values, dict):
        raise TypeError("Expected a table for engines")
    config = _read_settings(Config(), values, warnings)
    engines = config.engines
    # Read the writer first so script stages inherit its configured engine and model.
    for stage in ("script_writer", "review", "script_expander", "script_editor"):
        defaults = (
            engines["script_writer"] if stage.startswith("script_") else engines[stage]
        )
        engines[stage] = _read_settings(
            defaults, engine_values.pop(stage, {}), warnings, f"engines.{stage}."
        )
    for stage in engine_values:
        name = f"engines.{stage}"
        warnings.append(f"Unknown config key: {name!r}")
    return config, warnings
