import shutil
import sys

import pytest

from papercast import paths


@pytest.mark.skipif(shutil.which("ffmpeg") is None, reason="requires ffmpeg")
def test_sample_uses_config_and_overwrites_output(home, invoke):
    invoke("config", "set", "audio.backend", "fake")
    invoke("config", "set", "audio.speed", "0.9")
    sample = home / "tmp" / "tts-sample.m4a"

    configured = invoke("tts-sample")
    assert configured["path"] == str(sample)
    assert configured["backend"] == "fake"
    assert configured["speed"] == 0.9
    assert configured["duration_s"] > 0
    assert sample.stat().st_size > 0
    sample.write_bytes(b"previous sample")
    invoke("config", "set", "audio.backend", "qwen3")

    overridden = invoke("tts-sample", "--backend", "fake", "--speed", "1.25")
    assert overridden["path"] == str(sample)
    assert overridden["backend"] == "fake"
    assert overridden["speed"] == 1.25
    assert overridden["duration_s"] < configured["duration_s"]
    assert sample.read_bytes() != b"previous sample"
    assert list(sample.parent.iterdir()) == [sample]
    assert set(home.iterdir()) == {paths.config_path(home), sample.parent}


def test_sample_reports_missing_backend(invoke, monkeypatch):
    monkeypatch.setitem(sys.modules, "mlx", None)
    failure = invoke("tts-sample", "--backend", "qwen3", exit_code=1)
    assert failure["error"]["message"] == "install the tts extra: uv sync --extra tts"


def test_sample_rejects_invalid_speed(home, invoke):
    failure = invoke("tts-sample", "--backend", "fake", "--speed", "nan", exit_code=2)
    assert failure["error"]["message"] == "--speed must be between 0.8 and 1.5"
    assert not home.exists()
