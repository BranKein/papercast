import builtins
import json
import sys
import wave
from pathlib import Path
from types import SimpleNamespace

import pytest

from papercast.stages import audio
from papercast.stages.audio import (
    BUNDLED_VOICES,
    REF_TEXT,
    SR,
    AudioResult,
    _median_pitch,
    _qwen3,
    ensure_voices,
    render,
    timings_from_cache,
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


def test_fake_writes_timings_and_reuses_cached_lines(audio_paths):
    script = make_script("가", "나다", "라마바", "사")
    script["chapters"].append({"start_line": 2})
    script["lines"][2]["pause_after_ms"] = 625
    timings = audio_paths["out_m4a"].with_name("timings.json")

    first = render(script, backend="fake", convert=write_marker, **audio_paths)
    expected = {
        "version": 1,
        "duration_s": 1.915,
        "lines": [
            {"start_s": 0.0, "end_s": 0.02},
            {"start_s": 0.37, "end_s": 0.41},
            {"start_s": 1.21, "end_s": 1.27},
            {"start_s": 1.895, "end_s": 1.915},
        ],
    }
    assert json.loads(timings.read_text(encoding="utf-8")) == expected
    assert timings_from_cache(script, audio_paths["cache_dir"]) == expected
    timings.unlink()
    second = render(script, backend="fake", convert=write_marker, **audio_paths)
    assert first == AudioResult(1.915, 4, 4)
    assert second == AudioResult(1.915, 4, 0)
    assert json.loads(timings.read_text(encoding="utf-8")) == expected


def test_timings_from_cache_requires_line_wavs(tmp_path):
    with pytest.raises(FileNotFoundError, match="000.wav"):
        timings_from_cache(make_script("가"), tmp_path)


@pytest.mark.parametrize(
    ("sample_rate", "truncate", "error"),
    [(16_000, False, "expected 24 kHz mono PCM16"), (SR, True, "incomplete WAV data")],
)
def test_timings_from_cache_rejects_invalid_line_wavs(
    tmp_path, sample_rate, truncate, error
):
    cached = tmp_path / "000.wav"
    with wave.open(str(cached), "wb") as wav:
        wav.setparams((1, 2, sample_rate, 0, "NONE", "not compressed"))
        wav.writeframes(bytes(10))
    if truncate:
        cached.write_bytes(cached.read_bytes()[:-2])

    with pytest.raises(ValueError, match=error):
        timings_from_cache(make_script("가"), tmp_path)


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
    monkeypatch.setitem(sys.modules, "mlx", SimpleNamespace(core=SimpleNamespace()))
    monkeypatch.setitem(sys.modules, "mlx.core", SimpleNamespace())
    monkeypatch.setitem(
        sys.modules,
        "mlx_audio.utils",
        SimpleNamespace(load_audio=lambda *a, **kw: None),
    )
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


@pytest.mark.parametrize("resume", [False, True])
def test_qwen3_anchors_each_speaker_to_cached_first_line(
    audio_paths, monkeypatch, resume
):
    np = pytest.importorskip("numpy")
    calls, loaded = [], []

    def write(path, samples, sample_rate, **kwargs):
        with wave.open(str(path), "wb") as wav:
            wav.setparams((1, 2, sample_rate, 0, "NONE", "not compressed"))
            wav.writeframes((samples * 32768).astype("<i2").tobytes())

    def read(path, **kwargs):
        with wave.open(str(path), "rb") as wav:
            return (
                np.frombuffer(wav.readframes(wav.getnframes()), dtype="<i2").astype(
                    np.float32
                )
                / 32768,
                wav.getframerate(),
            )

    def load_audio(path, *, sample_rate):
        loaded.append(path)
        samples, actual_rate = read(path)
        assert actual_rate == sample_rate == SR
        return samples

    def generate(**kwargs):
        calls.append(kwargs)
        return [SimpleNamespace(audio=np.full(240, 0.123456 * len(calls)))]

    mx = SimpleNamespace(concatenate=np.concatenate)
    tts = SimpleNamespace(load_model=lambda _: SimpleNamespace(generate=generate))
    monkeypatch.setitem(sys.modules, "mlx", SimpleNamespace(core=mx))
    monkeypatch.setitem(sys.modules, "mlx.core", mx)
    monkeypatch.setitem(
        sys.modules, "mlx_audio", SimpleNamespace(tts=SimpleNamespace(utils=tts))
    )
    monkeypatch.setitem(sys.modules, "mlx_audio.tts", SimpleNamespace(utils=tts))
    monkeypatch.setitem(sys.modules, "mlx_audio.tts.utils", tts)
    monkeypatch.setitem(
        sys.modules, "mlx_audio.utils", SimpleNamespace(load_audio=load_audio)
    )
    monkeypatch.setitem(
        sys.modules, "soundfile", SimpleNamespace(write=write, read=read)
    )
    monkeypatch.setitem(
        sys.modules,
        "pyloudnorm",
        SimpleNamespace(
            Meter=lambda _: SimpleNamespace(integrated_loudness=lambda _: float("inf"))
        ),
    )
    voices = audio_paths["voices_dir"]
    voices.mkdir()
    for speaker, value in (("A", 0.3), ("B", 0.4)):
        write(voices / f"{speaker}.wav", np.full(120, value), SR)
    script = make_script(
        "first A", "first B", "second A", "second B", "third A", "third B"
    )

    def stop(done, total):
        if done == 2:
            raise RuntimeError("stopped")

    if resume:
        with pytest.raises(RuntimeError, match="stopped"):
            render(
                script,
                backend="qwen3",
                progress=stop,
                convert=write_marker,
                **audio_paths,
            )
        assert len(calls) == 2
        assert loaded == []

    result = render(script, backend="qwen3", convert=write_marker, **audio_paths)
    assert result.lines_new == (4 if resume else 6)
    assert [call["text"] for call in calls] == [
        line["tts_text"] for line in script["lines"]
    ]
    for i, speaker in enumerate(("A", "B")):
        assert calls[i]["ref_audio"] == str(voices / f"{speaker}.wav")
        assert calls[i]["ref_text"] == REF_TEXT[speaker]
        first = audio_paths["cache_dir"] / f"{i:03d}.wav"
        expected = np.concatenate((read(voices / f"{speaker}.wav")[0], read(first)[0]))
        for call in (calls[i + 2], calls[i + 4]):
            np.testing.assert_array_equal(call["ref_audio"], expected)
            assert (
                call["ref_text"]
                == REF_TEXT[speaker] + " " + script["lines"][i]["tts_text"]
            )
            assert call["lang_code"] == "Korean"
    assert loaded == [
        str(voices / "A.wav"),
        str(audio_paths["cache_dir"] / "000.wav"),
        str(voices / "B.wav"),
        str(audio_paths["cache_dir"] / "001.wav"),
    ]


@pytest.mark.parametrize("frequency", [110, 175, 185, 250])
def test_median_pitch_detects_fundamental(frequency):
    np = pytest.importorskip("numpy")
    phase = 2 * np.pi * frequency * np.arange(SR) / SR
    tone = 0.3 * np.sin(phase) + 0.2 * np.sin(2 * phase)
    samples = np.r_[np.zeros(SR // 2), tone, np.zeros(SR // 2)]
    assert _median_pitch(samples, SR) == pytest.approx(frequency, rel=0.01)
    assert _median_pitch(np.zeros(SR), SR) == float("inf")


@pytest.mark.parametrize("existing_a", [False, True])
def test_ensure_voices_copies_bundled_without_tts(tmp_path, monkeypatch, existing_a):
    voices = tmp_path / "voices"
    if existing_a:
        voices.mkdir()
        (voices / "A.wav").write_bytes(b"existing reference")
    original_import = builtins.__import__

    def guard_import(name, *args, **kwargs):
        assert name.split(".")[0] not in {"mlx", "mlx_audio", "soundfile"}
        return original_import(name, *args, **kwargs)

    monkeypatch.setattr(builtins, "__import__", guard_import)
    ensure_voices(voices)
    ensure_voices(voices)

    for speaker in REF_TEXT:
        expected = (
            b"existing reference"
            if speaker == "A" and existing_a
            else (BUNDLED_VOICES / f"{speaker}.wav").read_bytes()
        )
        assert (voices / f"{speaker}.wav").read_bytes() == expected
    assert sorted(path.name for path in voices.iterdir()) == ["A.wav", "B.wav"]


def test_bundled_copy_preserves_concurrently_published_voice(tmp_path, monkeypatch):
    original_link = Path.hardlink_to

    def publish_first(path, target):
        path.write_bytes(b"concurrent reference")
        original_link(path, target)

    monkeypatch.setattr(Path, "hardlink_to", publish_first)
    ensure_voices(tmp_path)

    for speaker in REF_TEXT:
        assert (tmp_path / f"{speaker}.wav").read_bytes() == b"concurrent reference"
    assert sorted(path.name for path in tmp_path.iterdir()) == ["A.wav", "B.wav"]


@pytest.mark.parametrize("speaker", ["A", "B"])
def test_bundled_voices_are_pcm16_mono_24khz(speaker):
    with wave.open(str(BUNDLED_VOICES / f"{speaker}.wav"), "rb") as wav:
        assert wav.getnchannels() == 1
        assert wav.getsampwidth() == 2
        assert wav.getframerate() == SR
        assert wav.getcomptype() == "NONE"
        assert wav.getnframes() > 0


@pytest.mark.parametrize("pitches", [(250, 110), (250,) * 8])
def test_b_reference_retries_and_only_publishes_low_pitch(
    tmp_path, monkeypatch, pitches
):
    monkeypatch.setattr(audio, "BUNDLED_VOICES", tmp_path / "no-bundled-voices")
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
