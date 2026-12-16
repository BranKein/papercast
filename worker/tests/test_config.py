import pytest

from papercast.config import EngineConfig, load
from papercast.paths import config_path


def test_defaults_when_config_is_missing(home):
    config, warnings = load(config_path(home))
    assert config.default_target == "review"
    assert config.items_per_tick == 1
    assert config.tick_interval_hours == 6
    assert config.engines["review"] == EngineConfig("claude", "codex")
    for stage in ("script_writer", "script_editor"):
        assert config.engines[stage] == EngineConfig("codex", "claude")
    assert config.engine_limits.claude_min_remaining_pct == 15
    assert config.engine_limits.codex_min_remaining_pct == 15
    assert config.audio.backend == "qwen3"
    assert warnings == []


def test_config_overrides_and_warns_about_unknown_keys(home):
    home.mkdir()
    path = config_path(home)
    path.write_text(
        """
        tick_interval_hours = 3
        unexpected = true
        [engines.review]
        fallback_model = "gpt-6.2"
        [engines.script_writer]
        engine = "fake"
        model = "test"
        fallback_model = "opus"
        [engines.script_editor]
        model = "editor"
        extra = 1
        [engines.other]
        engine = "fake"
        [engine_limits]
        codex_min_remaining_pct = 25
        [audio]
        backend = "fake"
        """,
        encoding="utf-8",
    )
    config, warnings = load(path)
    assert config.tick_interval_hours == 3
    assert config.engines["review"] == EngineConfig(
        "claude", "codex", fallback_model="gpt-6.2"
    )
    assert config.engines["script_writer"] == EngineConfig(
        "fake", "claude", "test", "opus"
    )
    assert config.engines["script_editor"] == EngineConfig(
        "fake", "claude", "editor", "opus"
    )
    assert config.engine_limits.codex_min_remaining_pct == 25
    assert config.audio.backend == "fake"
    assert warnings == [
        "Unknown config key: 'unexpected'",
        "Unknown config key: 'engines.script_editor.extra'",
        "Unknown config key: 'engines.other'",
    ]


@pytest.mark.parametrize("stage", ["script_expander", "scrip_expander"])
def test_removed_or_misspelled_engine_stage_warns_and_keeps_rest(home, stage):
    """A leftover section for the removed expander stage (or a typo) must warn, not break loading."""
    home.mkdir()
    path = config_path(home)
    path.write_text(
        f'[engines.{stage}]\nmodel = "gpt-6.2-sol"\n'
        '[engines.script_writer]\nmodel = "opus"\n',
        encoding="utf-8",
    )
    config, warnings = load(path)
    assert warnings == [f"Unknown config key: 'engines.{stage}'"]
    assert config.engines["script_writer"].model == "opus"
    assert stage not in config.engines


def test_invalid_model_values_keep_stage_defaults(home):
    home.mkdir()
    path = config_path(home)
    path.write_text(
        '[engines.review]\nmodel = "-flag"\nfallback_model = 1\n'
        '[engines.script_writer]\nmodel = "vendor/model:1[preview]"\n'
        '[engines.script_editor]\nmodel = "has space"\n',
        encoding="utf-8",
    )
    settings, warnings = load(path)
    assert settings.engines["review"] == EngineConfig("claude", "codex")
    assert settings.engines["script_editor"].model == "vendor/model:1[preview]"
    assert warnings == [
        "Invalid value for 'engines.review.model'",
        "Invalid value for 'engines.review.fallback_model'",
        "Invalid value for 'engines.script_editor.model'",
    ]
