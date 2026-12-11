import json

import pytest

from papercast import config, paths
from papercast.cli import main


def call(capsys, *argv):
    code = main(["config", *argv, "--json"])
    captured = capsys.readouterr()
    assert captured.err == ""
    return code, json.loads(captured.out)


def test_get_defaults_without_creating_home(home, capsys):
    code, out = call(capsys, "get")
    assert code == 0
    assert out == {
        "v": 1,
        "ok": True,
        "data": {"config": config.get(paths.config_path(home))},
    }
    values = out["data"]["config"]
    assert len(values) == 30
    assert values["items_per_tick"] == 1
    assert values["engines.review.engine"] == "claude"
    assert values["engines.review.fallback_model"] == ""
    assert values["engine_limits.claude_min_remaining_pct"] == 15
    assert values["audio.backend"] == "qwen3"
    assert values["audio.speed"] == 1.0
    assert values["ui.palette"] == "ink"
    assert values["ui.mode"] == "system"
    assert values["ui.auto_run"] == "false"
    assert values["ui.subtitle_style"] == "list"
    assert values["sync.api_base_url"] == ""
    assert values["sync.google_desktop_client_id"] == ""
    assert values["sync.google_desktop_client_secret"] == ""
    assert not home.exists()


def test_get_single_key(home, capsys):
    code, out = call(capsys, "get", "items_per_tick")
    assert code == 0
    assert out == {"v": 1, "ok": True, "data": {"key": "items_per_tick", "value": 1}}


@pytest.mark.parametrize(
    ("key", "value", "expected", "previous"),
    [
        ("items_per_tick", "6", 6, 1),
        ("tick_interval_hours", "12", 12, 6),
        ("default_target", "audio", "audio", "review"),
        ("engines.review.engine", "codex", "codex", "claude"),
        ("engines.review.fallback", "", "", "codex"),
        ("engines.review.fallback_model", "gpt-6.2", "gpt-6.2", ""),
        (
            "engines.script_writer.model",
            "vendor/model:1[preview]",
            "vendor/model:1[preview]",
            "",
        ),
        ("engine_limits.claude_min_remaining_pct", "25", 25, 15),
        ("audio.backend", "fake", "fake", "qwen3"),
        ("audio.backend", "supertonic", "supertonic", "qwen3"),
        ("audio.speed", "1.25", 1.25, 1.0),
        ("ui.palette", "celadon", "celadon", "ink"),
        ("ui.mode", "dark", "dark", "system"),
        ("ui.auto_run", "true", "true", "false"),
        ("ui.subtitle_style", "chat", "chat", "list"),
        (
            "sync.api_base_url",
            "https://api.example.test/v0///",
            "https://api.example.test/v0",
            "",
        ),
        ("sync.api_base_url", "http://127.0.0.1:8000/", "http://127.0.0.1:8000", ""),
        ("sync.api_base_url", "http://localhost:8000/", "http://localhost:8000", ""),
        ("sync.api_base_url", "", "", ""),
    ],
)
def test_set_converts_and_round_trips(home, capsys, key, value, expected, previous):
    code, out = call(capsys, "set", key, value)
    assert code == 0
    assert out == {
        "v": 1,
        "ok": True,
        "data": {"key": key, "value": expected, "previous": previous},
    }
    path = paths.config_path(home)
    assert config.get(path, key) == expected
    settings, warnings = config.load(path)
    assert warnings == []
    if key == "items_per_tick":
        assert settings.items_per_tick == expected
    elif key == "audio.backend":
        assert settings.audio.backend == expected


@pytest.mark.parametrize(
    ("action", "key", "value"),
    [
        ("get", "missing", None),
        ("get", "engines.other.engine", None),
        ("set", "missing", "6"),
        ("set", "engines.other.engine", "codex"),
        ("set", "engines.review", "codex"),
        ("set", "items_per_tick", "1.5"),
        ("set", "items_per_tick", "true"),
        ("set", "default_target", "invalid"),
        ("set", "engines.review.engine", "invalid"),
        ("set", "engines.review.fallback", "invalid"),
        ("set", "audio.backend", "invalid"),
        ("set", "audio.speed", "0.7"),
        ("set", "audio.speed", "1.6"),
        ("set", "audio.speed", "nan"),
        ("set", "audio.speed", "inf"),
        ("set", "audio.speed", "abc"),
        ("set", "ui.palette", "invalid"),
        ("set", "ui.mode", "invalid"),
        ("set", "ui.auto_run", "invalid"),
        ("set", "ui.subtitle_style", "invalid"),
        ("set", "sync.api_base_url", "http://api.example.test"),
        ("set", "sync.api_base_url", "http://localhost.example.test"),
        ("set", "sync.api_base_url", "http://127.0.0.1@example.test"),
        ("set", "sync.api_base_url", "https://"),
        ("set", "sync.api_base_url", "ftp://localhost"),
    ],
)
def test_invalid_input_preserves_file(home, capsys, action, key, value):
    home.mkdir()
    path = paths.config_path(home)
    original = b"# Keep this comment\nitems_per_tick = 3\n"
    path.write_bytes(original)
    args = [action, key] if value is None else [action, key, value]
    code, out = call(capsys, *args)
    assert code == 1
    assert out["v"] == 1
    assert out["ok"] is False
    assert out["error"]["code"] == "error"
    if key in ("audio.speed", "sync.api_base_url"):
        assert out["error"]["message"] == f"Invalid value for config key {key!r}"
    assert path.read_bytes() == original
    assert list(home.iterdir()) == [path]


def test_set_preserves_overrides_and_writer_inheritance(home, capsys):
    home.mkdir()
    path = paths.config_path(home)
    path.write_text('items_per_tick = 3\n[engines.script_writer]\nengine = "fake"\n')
    code, out = call(capsys, "set", "engines.script_editor.model", "editor")
    assert code == 0
    assert out["data"]["previous"] == ""
    values = config.get(path)
    assert values["items_per_tick"] == 3
    assert values["engines.script_editor.engine"] == "fake"
    assert values["engines.script_editor.model"] == "editor"
    assert values["engines.script_expander.engine"] == "fake"
    assert values["engines.review.engine"] == "claude"
    assert values["engines.review.fallback_model"] == ""


@pytest.mark.parametrize("content", ["items_per_tick = true\n", "invalid TOML"])
def test_invalid_existing_file_is_not_overwritten(home, capsys, content):
    home.mkdir()
    path = paths.config_path(home)
    path.write_text(content)
    code, out = call(capsys, "set", "items_per_tick", "6")
    assert code == 1
    assert out["ok"] is False
    assert path.read_text() == content


def test_failed_replace_preserves_original_and_cleans_temp(home, capsys, monkeypatch):
    home.mkdir()
    path = paths.config_path(home)
    path.write_text("items_per_tick = 3\n")

    def fail_replace(*args):
        raise OSError("replace failed")

    monkeypatch.setattr(config.os, "replace", fail_replace)
    code, out = call(capsys, "set", "items_per_tick", "6")
    assert code == 1
    assert out["ok"] is False
    assert path.read_text() == "items_per_tick = 3\n"
    assert list(home.iterdir()) == [path]


def test_global_options_and_plain_output(home, capsys, tmp_path):
    other = tmp_path / "other"
    assert (
        main(["--home", str(other), "--json", "config", "set", "items_per_tick", "4"])
        == 0
    )
    assert json.loads(capsys.readouterr().out)["ok"] is True
    assert config.get(paths.config_path(other), "items_per_tick") == 4
    assert not home.exists()
    assert main(["config", "get", "audio.backend"]) == 0
    assert capsys.readouterr().out == "audio.backend = qwen3\n"


@pytest.mark.parametrize(
    "args", [[], ["set"], ["set", "items_per_tick"], ["get", "a", "b"]]
)
def test_usage_errors(capsys, args):
    code, out = call(capsys, *args)
    assert code == 2
    assert out["ok"] is False
    assert out["error"]["code"] == "usage"


@pytest.mark.parametrize("field", ["model", "fallback_model"])
@pytest.mark.parametrize("value", ["-flag", "has space", "name\n", "x" * 101])
def test_rejects_invalid_model_names(home, capsys, field, value):
    key = f"engines.review.{field}"
    assert main(["config", "set", key, "--json", "--", value]) == 1
    out = json.loads(capsys.readouterr().out)
    assert out["error"]["message"] == f"Invalid value for config key {key!r}"
    assert not home.exists()
