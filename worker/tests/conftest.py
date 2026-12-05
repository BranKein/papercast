import pytest


@pytest.fixture
def home(tmp_path, monkeypatch):
    root = tmp_path / "papercast"
    monkeypatch.setenv("PAPERCAST_HOME", str(root))
    return root
