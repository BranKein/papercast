from pathlib import Path

from papercast import paths


def test_home_precedence(home, tmp_path, monkeypatch):
    assert paths.home(tmp_path / "explicit") == tmp_path / "explicit"
    assert paths.home() == home
    monkeypatch.delenv("PAPERCAST_HOME")
    assert paths.home() == Path.home() / "Library/Application Support/Papercast"


def test_paths_are_relative_to_home(home):
    assert paths.db_path(home) == home / "papercast.db"
    assert paths.lock_path(home) == home / "papercast.lock"
    assert paths.library_dir(home) == home / "library"
    assert paths.jobs_dir(home) == home / "jobs"
    assert paths.logs_dir(home) == home / "logs"
    assert paths.config_path(home) == home / "config.toml"
