import json

from papercast.cli import main
from papercast.engines import observed


def call(home, capsys):
    assert main(["engines", "--home", str(home), "--json"]) == 0
    out, err = capsys.readouterr()
    assert err == ""
    payload = json.loads(out)
    assert payload["v"] == 1
    assert payload["ok"] is True
    return payload["data"]["engines"]


def test_engines_uses_catalog_then_observation(home, tmp_path, monkeypatch, capsys):
    monkeypatch.setenv("PATH", str(tmp_path))
    claude = tmp_path / "claude"
    claude.write_text("#!/bin/sh\nexit 1\n")
    claude.chmod(0o700)
    codex = tmp_path / "codex"
    codex.write_text(
        """#!/bin/sh
printf '%s' '{"models":[{"slug":"gpt-6.2-sol","visibility":"list","priority":1}]}'
"""
    )
    codex.chmod(0o700)

    assert call(home, capsys) == {
        "claude": {
            "installed": True,
            "default_model": None,
            "default_source": None,
            "models": ["opus", "sonnet", "haiku"],
            "model_prefixes": ["claude-"],
        },
        "codex": {
            "installed": True,
            "default_model": "gpt-6.2-sol",
            "default_source": "catalog",
            "models": ["gpt-6.2-sol"],
            "model_prefixes": [],
        },
    }
    assert not home.exists()

    observed.record(home, "claude", "claude-sonnet-5-5")
    observed.record(home, "codex", "gpt-observed")
    result = call(home, capsys)
    assert result["claude"]["default_model"] == "claude-sonnet-5-5"
    assert result["codex"]["default_model"] == "gpt-observed"
    assert all(engine["default_source"] == "observed" for engine in result.values())


def test_engines_reports_missing_installations(home, tmp_path, monkeypatch, capsys):
    monkeypatch.setenv("PATH", str(tmp_path))
    result = call(home, capsys)
    for engine in result.values():
        assert engine["installed"] is False
        assert engine["default_model"] is None
        assert engine["default_source"] is None
    assert result["codex"]["models"] == []
