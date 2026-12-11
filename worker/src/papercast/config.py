import json
import os
import re
import tempfile
import tomllib
from dataclasses import asdict, dataclass, field, fields, is_dataclass, replace
from pathlib import Path
from unicodedata import category
from urllib.parse import urlsplit

_MODEL_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._:/\[\]-]{0,99}")
_MODEL_FIELDS = ("model", "fallback_model")

GOOGLE_DESKTOP_KEYS = (
    "sync.google_desktop_client_id",
    "sync.google_desktop_client_secret",
)


@dataclass(frozen=True)
class EngineConfig:
    engine: str
    fallback: str
    model: str = ""
    fallback_model: str = ""


@dataclass(frozen=True)
class EngineLimits:
    claude_min_remaining_pct: int = 15
    codex_min_remaining_pct: int = 15


@dataclass(frozen=True)
class AudioConfig:
    backend: str = "qwen3"
    speed: float = 1.0


@dataclass(frozen=True)
class UiConfig:
    palette: str = "ink"
    mode: str = "system"
    auto_run: str = "false"
    subtitle_style: str = "list"


@dataclass(frozen=True)
class SyncConfig:
    api_base_url: str = ""
    google_desktop_client_id: str = field(default="", repr=False)
    google_desktop_client_secret: str = field(default="", repr=False)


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
    ui: UiConfig = field(default_factory=UiConfig)
    sync: SyncConfig = field(default_factory=SyncConfig)


def _valid_model(value: object) -> bool:
    return isinstance(value, str) and (
        value == "" or _MODEL_NAME.fullmatch(value) is not None
    )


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
        if isinstance(defaults, EngineConfig) and key in _MODEL_FIELDS:
            if not _valid_model(value):
                warnings.append(f"Invalid value for {name!r}")
                continue
        elif is_dataclass(default):
            value = _read_settings(default, value, warnings, f"{name}.")
        elif name == "audio.speed" and type(value) in (int, float):
            value = parse_audio_speed(value)
        elif type(value) is not type(default):
            raise TypeError(f"Invalid type for config key {name!r}")
        elif name == "sync.api_base_url":
            value = parse_sync_api_base_url(value)
        elif name in GOOGLE_DESKTOP_KEYS:
            value = _parse_google_desktop_value(name, value)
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


def _flatten(values: dict, prefix: str = "") -> dict:
    result = {}
    for key, value in values.items():
        name = f"{prefix}{key}"
        if isinstance(value, dict):
            result.update(_flatten(value, f"{name}."))
        else:
            result[name] = value
    return result


def get(path: Path, key: str | None = None):
    settings, _ = load(path)
    values = _flatten(asdict(settings))
    if key is None:
        return values
    if key not in values:
        raise ValueError(f"Unknown config key: {key!r}")
    return values[key]


def _toml(values: dict, prefix: str = "") -> str:
    lines = []
    for key, value in values.items():
        if isinstance(value, dict):
            continue
        if type(value) not in (str, int, float, bool):
            raise TypeError(f"Unsupported config value for {key!r}")
        lines.append(f"{json.dumps(key)} = {json.dumps(value, ensure_ascii=False)}")
    for key, value in values.items():
        if isinstance(value, dict):
            name = f"{prefix}.{json.dumps(key)}" if prefix else json.dumps(key)
            lines.extend((f"\n[{name}]", _toml(value, name)))
    return "\n".join(lines) + "\n"


def parse_audio_speed(value: str | float) -> float:
    try:
        speed = float(value)
    except (ValueError, OverflowError):
        raise ValueError("Invalid value for config key 'audio.speed'") from None
    if not 0.8 <= speed <= 1.5:
        raise ValueError("Invalid value for config key 'audio.speed'")
    return speed


def parse_sync_api_base_url(value: str) -> str:
    if not value:
        return ""
    try:
        url = urlsplit(value)
        _ = url.port  # Validate the port when one is supplied.
        if (
            url.hostname
            and url.username is None
            and "?" not in value
            and "#" not in value
            and not any(char.isspace() or ord(char) < 32 for char in value)
            and (
                value.startswith("https://")
                or (
                    value.startswith("http://")
                    and url.hostname in ("127.0.0.1", "localhost")
                )
            )
        ):
            return value.rstrip("/")
    except ValueError:
        pass
    raise ValueError("Invalid value for config key 'sync.api_base_url'")


def _parse_google_desktop_value(key: str, value: str) -> str:
    if len(value) > 256 or any(
        char.isspace() or category(char) in ("Cc", "Cs") for char in value
    ):
        raise ValueError(f"Invalid value for config key {key!r}")
    return value


def set_value(path: Path, key: str, value: str) -> dict:
    previous = get(path, key)
    default = _flatten(asdict(Config()))[key]
    if key == "audio.speed":
        converted = parse_audio_speed(value)
    elif type(default) in (int, float):
        try:
            converted = type(default)(value)
        except ValueError:
            raise ValueError(f"Invalid type for config key {key!r}") from None
    else:
        converted = value
    choices = None
    if key == "default_target":
        choices = ("review", "script", "audio")
    elif key == "audio.backend":
        choices = ("qwen3", "supertonic", "fake")
    elif key == "ui.palette":
        choices = ("ink", "metro", "celadon")
    elif key == "ui.mode":
        choices = ("light", "dark", "system")
    elif key == "ui.auto_run":
        choices = ("true", "false")
    elif key == "ui.subtitle_style":
        choices = ("list", "chat")
    elif key == "sync.api_base_url":
        converted = parse_sync_api_base_url(converted)
    elif key in GOOGLE_DESKTOP_KEYS:
        converted = _parse_google_desktop_value(key, converted)
    elif key.startswith("engines."):
        if key.endswith(".engine"):
            choices = ("claude", "codex", "fake")
        elif key.endswith(".fallback"):
            choices = ("claude", "codex", "fake", "")
        elif key.rsplit(".", 1)[-1] in _MODEL_FIELDS and not _valid_model(converted):
            raise ValueError(f"Invalid value for config key {key!r}")
    if choices is not None and converted not in choices:
        raise ValueError(f"Invalid value for config key {key!r}")

    try:
        with path.open("rb") as stream:
            values = tomllib.load(stream)
    except FileNotFoundError:
        values = {}
    table = values
    parts = key.split(".")
    for part in parts[:-1]:
        table = table.setdefault(part, {})
    table[parts[-1]] = converted
    # shortcut: rewriting drops TOML comments; use a preserving writer if comments become user data.
    content = _toml(values)
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = None
    try:
        with tempfile.NamedTemporaryFile(
            mode="w", encoding="utf-8", dir=path.parent, delete=False
        ) as stream:
            temporary = Path(stream.name)
            stream.write(content)
        load(temporary)
        os.replace(temporary, path)
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)
    return {"key": key, "value": converted, "previous": previous}
