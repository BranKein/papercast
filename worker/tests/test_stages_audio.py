import sys
import wave

import pytest

from papercast.stages.audio import AudioResult, render


@pytest.fixture
def audio_paths(tmp_path):
    return {
        "out_m4a": tmp_path / "library" / "paper" / "episode.m4a",
        "cache_dir": tmp_path / "lines",
        "voices_dir": tmp_path / "voices",
    }


def make_script(*texts):
    return {
        "lines": [
            {"speaker": "AB"[i % 2], "tts_text": text, "style": "warm"}
            for i, text in enumerate(texts)
        ],
        "chapters": [{"start_line": 0}],
    }


def test_fake_writes_pcm_and_calls_converter(audio_paths):
    progress = []
    calls = []

    def convert(wav, m4a):
        calls.append(m4a.name)
        with wave.open(str(wav), "rb") as audio:
            assert (
                audio.getnchannels(),
                audio.getsampwidth(),
                audio.getframerate(),
            ) == (
                1,
                2,
                24_000,
            )
            assert audio.getnframes() == 24_000 * 0.45
            assert audio.readframes(audio.getnframes()) == bytes(21_600)
        m4a.write_bytes(b"converted")

    result = render(
        make_script("안녕", "반가워"),
        backend="fake",
        progress=lambda done, total: progress.append((done, total)),
        convert=convert,
        **audio_paths,
    )

    assert result == AudioResult(0.45, 2, 2)
    assert progress == [(1, 2), (2, 2)]
    assert calls == ["episode.m4a"]
    assert audio_paths["out_m4a"].read_bytes() == b"converted"
    assert sorted(path.name for path in audio_paths["cache_dir"].iterdir()) == [
        "000.wav",
        "001.wav",
    ]
    assert not audio_paths["voices_dir"].exists()


def write_marker(wav, m4a):
    m4a.write_bytes(b"converted")


def test_fake_reuses_cached_lines(audio_paths):
    script = make_script("안녕", "반가워")
    first = render(script, backend="fake", convert=write_marker, **audio_paths)
    second = render(script, backend="fake", convert=write_marker, **audio_paths)
    assert first == AudioResult(0.45, 2, 2)
    assert second == AudioResult(0.45, 2, 0)


def test_fake_resumes_after_progress_callback_stops_render(audio_paths):
    def stop(done, total):
        raise RuntimeError("stopped")

    script = make_script("안녕", "반가워")
    with pytest.raises(RuntimeError, match="stopped"):
        render(
            script, backend="fake", progress=stop, convert=write_marker, **audio_paths
        )

    assert not audio_paths["out_m4a"].exists()
    assert render(
        script, backend="fake", convert=write_marker, **audio_paths
    ) == AudioResult(0.45, 2, 1)


@pytest.mark.parametrize(
    ("chapter_start", "pause", "expected_frames"),
    [
        (False, 200, 9_360),
        (False, 600, 15_360),
        (True, 600, 20_160),
        (True, 1200, 29_760),
    ],
)
def test_fake_uses_longer_of_chapter_or_script_pause(
    audio_paths, chapter_start, pause, expected_frames
):
    script = make_script("가", "나")
    script["lines"][0]["pause_after_ms"] = pause
    script["lines"][1]["pause_after_ms"] = 1_200
    if chapter_start:
        script["chapters"].append({"start_line": 1})

    def convert(wav, m4a):
        with wave.open(str(wav), "rb") as audio:
            assert audio.getnframes() == expected_frames
        write_marker(wav, m4a)

    result = render(script, backend="fake", convert=convert, **audio_paths)
    assert result.duration_s == expected_frames / 24_000


def test_unknown_backend_errors(audio_paths):
    with pytest.raises(ValueError, match="Unknown audio backend: 'other'"):
        render(make_script("가"), backend="other", **audio_paths)


def test_qwen3_reports_missing_extra(audio_paths, monkeypatch):
    monkeypatch.setitem(sys.modules, "mlx_audio", None)
    with pytest.raises(
        RuntimeError, match="install the tts extra: uv sync --extra tts"
    ) as exc:
        render(make_script("가"), backend="qwen3", **audio_paths)
    assert isinstance(exc.value.__cause__, ImportError)


def test_fake_reports_missing_converter(audio_paths, monkeypatch):
    monkeypatch.setenv("PATH", "")
    with pytest.raises(
        RuntimeError, match="M4A conversion requires afconvert or ffmpeg"
    ):
        render(make_script("가"), backend="fake", **audio_paths)
    assert not audio_paths["out_m4a"].exists()
