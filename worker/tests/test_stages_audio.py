import sys
import wave
from types import SimpleNamespace

import pytest

from papercast.stages.audio import (
    REF_TEXT,
    SR,
    AudioResult,
    _median_pitch,
    _qwen3,
    ensure_voices,
    render,
)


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


def test_qwen3_base_passes_lang_code(audio_paths, monkeypatch):
    np = pytest.importorskip("numpy")
    voices = audio_paths["voices_dir"]
    voices.mkdir()
    for speaker in REF_TEXT:
        (voices / f"{speaker}.wav").touch()
    calls = []

    def generate(**kwargs):
        calls.append(kwargs)
        return [SimpleNamespace(audio=np.zeros(SR))]

    tts = SimpleNamespace(load_model=lambda _: SimpleNamespace(generate=generate))
    monkeypatch.setitem(
        sys.modules, "mlx_audio", SimpleNamespace(tts=SimpleNamespace(utils=tts))
    )
    monkeypatch.setitem(sys.modules, "mlx_audio.tts", SimpleNamespace(utils=tts))
    monkeypatch.setitem(sys.modules, "mlx_audio.tts.utils", tts)
    monkeypatch.setitem(sys.modules, "pyloudnorm", SimpleNamespace())
    monkeypatch.setitem(
        sys.modules, "soundfile", SimpleNamespace(write=lambda *a, **kw: None)
    )

    write_line, _ = _qwen3(voices)
    write_line(voices.parent / "line.wav", {"speaker": "A", "tts_text": "안녕"})

    assert calls == [
        {
            "text": "안녕",
            "ref_audio": str(voices / "A.wav"),
            "ref_text": REF_TEXT["A"],
            "lang_code": "Korean",
        }
    ]


@pytest.mark.parametrize("frequency", [110, 175, 185, 250])
def test_median_pitch_detects_fundamental(frequency):
    np = pytest.importorskip("numpy")
    phase = 2 * np.pi * frequency * np.arange(SR) / SR
    tone = 0.3 * np.sin(phase) + 0.2 * np.sin(2 * phase)
    samples = np.r_[np.zeros(SR // 2), tone, np.zeros(SR // 2)]
    assert _median_pitch(samples, SR) == pytest.approx(frequency, rel=0.01)
    assert _median_pitch(np.zeros(SR), SR) == float("inf")


@pytest.mark.parametrize("pitches", [(250, 110), (250,) * 8])
def test_b_reference_retries_and_only_publishes_low_pitch(
    tmp_path, monkeypatch, pitches
):
    np = pytest.importorskip("numpy")
    existing = tmp_path / "A.wav"
    existing.write_bytes(b"existing reference")
    calls = []
    written = []

    def generate_voice_design(*, text, language, instruct):
        pitch = pitches[len(calls)]
        calls.append(text)
        return [
            SimpleNamespace(audio=0.2 * np.sin(2 * np.pi * pitch * np.arange(SR) / SR))
        ]

    def write(path, samples, sample_rate):
        written.append(_median_pitch(samples, sample_rate))
        path.write_bytes(b"new reference")

    design = SimpleNamespace(generate_voice_design=generate_voice_design)
    tts = SimpleNamespace(load_model=lambda _: design)
    monkeypatch.setitem(
        sys.modules, "mlx_audio", SimpleNamespace(tts=SimpleNamespace(utils=tts))
    )
    monkeypatch.setitem(sys.modules, "mlx_audio.tts", SimpleNamespace(utils=tts))
    monkeypatch.setitem(sys.modules, "mlx_audio.tts.utils", tts)
    monkeypatch.setitem(sys.modules, "soundfile", SimpleNamespace(write=write))

    if pitches[-1] < 180:
        ensure_voices(tmp_path)
        ensure_voices(tmp_path)
        assert (tmp_path / "B.wav").read_bytes() == b"new reference"
        assert written == [pytest.approx(110, rel=0.01)]
    else:
        with pytest.raises(RuntimeError, match="below 180 Hz in 8 attempts"):
            ensure_voices(tmp_path)
        assert not (tmp_path / "B.wav").exists()
        assert not written
    assert calls == [REF_TEXT["B"]] * len(pitches)
    assert existing.read_bytes() == b"existing reference"


def test_fake_reports_missing_converter(audio_paths, monkeypatch):
    monkeypatch.setenv("PATH", "")
    with pytest.raises(
        RuntimeError, match="M4A conversion requires afconvert or ffmpeg"
    ):
        render(make_script("가"), backend="fake", **audio_paths)
    assert not audio_paths["out_m4a"].exists()
