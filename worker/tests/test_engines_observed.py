from concurrent.futures import ThreadPoolExecutor

import pytest

from papercast.engines import observed
from papercast.paths import observed_models_path


def test_record_preserves_other_engines(home):
    assert observed.read(home) == {}
    with ThreadPoolExecutor(max_workers=2) as pool:
        claude = pool.submit(observed.record, home, "claude", "claude-sonnet")
        codex = pool.submit(observed.record, home, "codex", "gpt-6.2-sol")
        claude.result()
        codex.result()
    assert observed.read(home) == {"claude": "claude-sonnet", "codex": "gpt-6.2-sol"}
    observed.record(home, "claude", "claude-opus")
    assert observed.read(home) == {"claude": "claude-opus", "codex": "gpt-6.2-sol"}


@pytest.mark.parametrize(
    ("data", "expected"),
    [
        (b"{", {}),
        (b"[]", {}),
        (b"\xff", {}),
        (b'{"claude": 3, "codex": "gpt"}', {"codex": "gpt"}),
    ],
)
def test_invalid_observations_are_ignored(home, data, expected):
    home.mkdir()
    observed_models_path(home).write_bytes(data)
    assert observed.read(home) == expected


def test_record_ignores_write_failure(home):
    home.touch()
    observed.record(home, "codex", "gpt")
    assert observed.read(home) == {}
