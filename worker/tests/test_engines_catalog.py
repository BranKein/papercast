import subprocess

import pytest

from papercast.engines import catalog


@pytest.fixture
def install_codex(tmp_path, monkeypatch):
    monkeypatch.setenv("PATH", str(tmp_path))
    monkeypatch.setenv("ANTHROPIC_API_KEY", "secret")

    def install(body):
        executable = tmp_path / "codex"
        executable.write_text(
            "#!/bin/sh\nset -eu\n"
            '[ "$#" = 2 ] && [ "$1" = debug ] && [ "$2" = models ] || exit 2\n'
            '[ -z "${ANTHROPIC_API_KEY:-}" ] || exit 3\n' + body,
            encoding="utf-8",
        )
        executable.chmod(0o700)

    return install


def test_lists_visible_models_in_priority_order(install_codex):
    install_codex(
        """printf '%s' '{"models":[
          {"slug":"last","visibility":"list"},
          {"slug":"hidden","visibility":"hide","priority":0},
          {"slug":"second","visibility":"list","priority":2},
          null,
          {"slug":"first","visibility":"list","priority":1}
        ]}'"""
    )
    assert catalog.codex_models() == ["first", "second", "last"]


@pytest.mark.parametrize("body", [None, "exit 1", "printf '{'", "printf '[]'"])
def test_unavailable_catalog_is_empty(install_codex, body):
    if body is not None:
        install_codex(body)
    assert catalog.codex_models() == []


def test_catalog_timeout_is_ignored(install_codex, monkeypatch):
    install_codex("exit 0")

    def time_out(args, *, timeout, **kwargs):
        assert timeout == 10
        raise subprocess.TimeoutExpired(args, timeout)

    monkeypatch.setattr(catalog.subprocess, "run", time_out)
    assert catalog.codex_models() == []
